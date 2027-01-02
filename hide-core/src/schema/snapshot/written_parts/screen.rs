//! The screen's own state: its settings, the Workspace in front and what the host answers.

use crate::agent_layout::Tab;
use crate::split_tree::{Area, Node, Split, SplitAxis};
use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use super::agents::resolution;
use super::kit::{first_run, first_run_choices};
use super::overview_graph::overview_graph_choices;
use super::pulls::{issue_reference, issue_settings_snapshot};
use super::suggestions::conductor_settings;
use super::views::{view_feedback_snapshot, view_layout_snapshot, view_limits_snapshot};
use super::workspaces::{
    agent_group_snapshot, agent_start_receipt_snapshot, recent_checkout, sidebar_project,
    sidebar_sections, workspace_registration,
};
use super::{Written, assert_described, text, value};
use crate::agent_permission::AgentPermission;
use crate::agent_state::sessions::RevisitMark;
use crate::checkout_git::{CatchUpView, Ci, CiState, CommitLink, GitState, Header};
use crate::guest_panes::GuestWorkFold;
use crate::model::{
    AgentLayoutSnapshot, AgentLogoMode, AgentOnboarding, AgentStartChoice, ColorTheme, CoreOptions,
    DeviceRegistration, LaneCallSide, LinkOpen, LinkOrigin, PairModeSnapshot, PairViewSnapshot,
    PaneTurnRowMode, PracticeProgress, RecentPlace, RestSections, RightPanelSection, ScreenIntro,
    SessionDraftSnapshot, SessionDraftsSnapshot, SidebarLens, Snapshot, TaskView, ThemePreference,
    TraySnapshot, UiStateSnapshot, WorkspaceViewSnapshot,
};
use crate::observed::{Freshness, Observation};
use crate::project_settings::{
    BaseBranchChoice, IssueSourceChoice, LinkScope, NewWorkLocation, Patch, ProjectSettings,
    RepositoryConnection, WriteState, WriteStatus,
};
use crate::runtime::RemoteCheck;
use crate::usage::prefs::{Pin, UsagePreferences};
use crate::workspace_views::Tool;
use hide_agent_adapter::usage::WindowKind;
use hide_agent_hooks::guardrails::Rules;
use hide_node_link::device::{HostConsent, HostIdentity};
use hide_node_link::worktrees::{CheckoutCommit, CheckoutGit};

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("RestSections", value(rest_sections())),
        ("UiState", value(ui_state_snapshot())),
        ("WorkspaceView", value(workspace_view_snapshot())),
        ("CheckoutCatchUp", value(CatchUpView::Running)),
        ("CheckoutCatchUp", value(CatchUpView::Busy)),
        ("CheckoutCatchUp", value(CatchUpView::Failed)),
        ("RepositoryConnection", value(RepositoryConnection::Auto)),
        (
            "RepositoryConnection",
            value(RepositoryConnection::Repository {
                repository: text("repository"),
            }),
        ),
        ("BaseBranchChoice", value(BaseBranchChoice::Auto)),
        (
            "BaseBranchChoice",
            value(BaseBranchChoice::Branch {
                branch: text("branch"),
            }),
        ),
        (
            "RecentPlace",
            value(RecentPlace::Pane {
                pane_id: text("pane_id"),
            }),
        ),
        (
            "RecentPlace",
            value(RecentPlace::Mission {
                mission_id: text("mission_id"),
            }),
        ),
        (
            "RecentPlace",
            value(RecentPlace::Automation {
                automation_id: text("automation_id"),
            }),
        ),
        (
            "RecentPlace",
            value(RecentPlace::Desk {
                bot: text("bot"),
                thread: Some(1),
            }),
        ),
    ]
}

fn revisit_mark() -> RevisitMark {
    RevisitMark {
        starred_at_unix_ms: Some(1),
        dismissed_ask_since: Some(1),
        session: Some(text("session")),
    }
}

fn guest_work_fold() -> GuestWorkFold {
    GuestWorkFold {
        device_id: text("device_id"),
        folder: text("folder"),
    }
}

fn link_scope() -> LinkScope {
    LinkScope {
        branch: Some(text("branch")),
        reference: issue_reference(),
    }
}

fn rules() -> Rules {
    Rules {
        worktree_folder: true,
        base_branch: true,
        agent_merge: true,
        git_commands: true,
        files: true,
        paths: vec![text("paths")],
        unknown: serde_json::Map::new(),
    }
}

fn project_settings() -> ProjectSettings {
    ProjectSettings {
        version: 1,
        device_id: text("device_id"),
        root: text("root"),
        name: Some(text("name")),
        repository: Some(RepositoryConnection::Repository {
            repository: text("repository"),
        }),
        issue_source: Some(IssueSourceChoice::Auto),
        new_work: Some(NewWorkLocation::Checkout),
        base_branch: Some(BaseBranchChoice::Branch {
            branch: text("branch"),
        }),
        auto_fetch: Some(true),
        link_scopes: BTreeMap::from([(text("link_scopes"), link_scope())]),
        guardrails: Some(rules()),
        agent_profiles: BTreeMap::from([(text("agent_profiles"), text("agent_profiles"))]),
        unknown: serde_json::Map::new(),
    }
}

fn patch() -> Patch {
    Patch {
        name: Some(text("name")),
        repository: Some(RepositoryConnection::Repository {
            repository: text("repository"),
        }),
        issue_source: Some(IssueSourceChoice::Auto),
        new_work: Some(NewWorkLocation::Checkout),
        base_branch: Some(BaseBranchChoice::Branch {
            branch: text("branch"),
        }),
        auto_fetch: Some(true),
        guardrails: Some(rules()),
        agent_profiles: Some(BTreeMap::from([(
            text("agent_profiles"),
            Some(text("agent_profiles")),
        )])),
    }
}

fn write_status() -> WriteStatus {
    WriteStatus {
        device_id: text("device_id"),
        root: text("root"),
        request_id: text("request_id"),
        state: WriteState::Pending,
        error: Some(text("error")),
        patch: patch(),
    }
}

fn practice_progress() -> PracticeProgress {
    PracticeProgress {
        version: 1,
        step: 1,
        finished: true,
    }
}

fn host_identity() -> HostIdentity {
    HostIdentity {
        user: text("user"),
        hostname: text("hostname"),
        port: 1,
        machine_id: Some(text("machine_id")),
        host_key_sha256: text("host_key_sha256"),
    }
}

fn host_consent() -> HostConsent {
    HostConsent {
        contract: 1,
        helper_root: text("helper_root"),
        cli_dir: Some(text("cli_dir")),
        granted_at_unix_ms: 1,
        identity: Some(host_identity()),
    }
}

fn device_registration() -> DeviceRegistration {
    DeviceRegistration {
        id: text("id"),
        label: text("label"),
        origin: LinkOrigin::Peer {
            key: text("key"),
            switched: true,
        },
        host_consent: Some(host_consent()),
    }
}

fn pin() -> Pin {
    Pin {
        agent: text("agent"),
        window: WindowKind::FiveHour,
    }
}

fn usage_preferences() -> UsagePreferences {
    UsagePreferences {
        pinned: vec![pin()],
        hidden: vec![text("hidden")],
    }
}

fn agent_start_choice() -> AgentStartChoice {
    AgentStartChoice {
        kind: Some(text("kind")),
        models: BTreeMap::from([(text("models"), text("models"))]),
        efforts: BTreeMap::from([(text("efforts"), text("efforts"))]),
    }
}

fn ui_state_snapshot() -> UiStateSnapshot {
    UiStateSnapshot {
        resolved_sessions: BTreeMap::from([(text("resolved_sessions"), resolution())]),
        revisit_sessions: BTreeMap::from([(text("revisit_sessions"), revisit_mark())]),
        pinned_sessions: BTreeMap::from([(text("pinned_sessions"), 1)]),
        stray_dismissals: Default::default(),
        session_resolution_inputs: BTreeMap::from([(text("session_resolution_inputs"), 1)]),
        session_collapsed_checkout_ids: vec![text("session_collapsed_checkout_ids")],
        session_open_folds: vec![text("session_open_folds")],
        left_sidebar_visible: true,
        device_rail_visible: true,
        right_panel_visible: true,
        right_panel_section: RightPanelSection::Overview,
        explorer_shown: Default::default(),
        expanded_paths: vec![text("expanded_paths")],
        device_expanded_paths: BTreeMap::from([(
            text("device_expanded_paths"),
            vec![text("device_expanded_paths")],
        )]),
        add_project_folder: Some(text("add_project_folder")),
        device_add_project_folders: BTreeMap::from([(
            text("device_add_project_folders"),
            text("device_add_project_folders"),
        )]),
        collapsed_workspace_ids: vec![text("collapsed_workspace_ids")],
        collapsed_checkout_ids: vec![text("collapsed_checkout_ids")],
        expanded_checkout_ids: vec![text("expanded_checkout_ids")],
        expanded_inactive_checkout_project_paths: vec![text(
            "expanded_inactive_checkout_project_paths",
        )],
        expanded_inactive_project_device_ids: vec![text("expanded_inactive_project_device_ids")],
        folded_guest_work: vec![guest_work_fold()],
        project_base_branches: BTreeMap::from([(
            text("project_base_branches"),
            text("project_base_branches"),
        )]),
        project_settings: BTreeMap::from([(text("project_settings"), project_settings())]),
        project_settings_writes: BTreeMap::from([(
            text("project_settings_writes"),
            write_status(),
        )]),
        expanded_agent_pane_ids: vec![text("expanded_agent_pane_ids")],
        sessions_expanded_agent_pane_ids: vec![text("sessions_expanded_agent_pane_ids")],
        sidebar_lens: SidebarLens::Projects,
        task_view: TaskView::Status,
        sidebar_project: Some(sidebar_project()),
        task_pr_only: true,
        task_board: true,
        sidebar_sections: sidebar_sections(),
        practice: BTreeMap::from([(text("practice"), practice_progress())]),
        practice_invite_closed: true,
        moving_cards: Default::default(),
        overview_graph: overview_graph_choices(),
        selected_path: Some(text("selected_path")),
        selected_pane_id: Some(text("selected_pane_id")),
        focus_from_engine: Default::default(),
        shortcut_bindings: BTreeMap::from([(text("shortcut_bindings"), text("shortcut_bindings"))]),
        shortcut_bindings_imported: Default::default(),
        browser_shortcut_bindings: BTreeMap::from([(
            text("browser_shortcut_bindings"),
            text("browser_shortcut_bindings"),
        )]),
        focused_device_id: Some(text("focused_device_id")),
        focused_checkout_id: Some(text("focused_checkout_id")),
        workspace_registrations: vec![workspace_registration()],
        device_registrations: vec![device_registration()],
        machine_label: Some(text("machine_label")),
        accent_hex: text("accent_hex"),
        theme: ThemePreference::System,
        agent_logo_mode: AgentLogoMode::Shown,
        pane_turn_row_mode: PaneTurnRowMode::OneLine,
        color_theme: ColorTheme::Hide,
        link_open: LinkOpen::Hide,
        interface_language: Some(json!({"any": 1})),
        usage: usage_preferences(),
        agent_onboarding: Some(AgentOnboarding::Pending),
        agent_onboarding_agents: vec![text("agent_onboarding_agents")],
        first_run: Some(first_run()),
        first_run_choices: first_run_choices(),
        desktop_notifications: true,
        product_analytics_enabled: true,
        rail_counts_shown: true,
        product_active_days: Default::default(),
        screen_intros_seen: BTreeSet::from([ScreenIntro::Factory]),
        sidebar_width: 1,
        font_size: 1.0,
        terminal_font_size: 1.0,
        terminal_font_family: text("terminal_font_family"),
        pane_text_scales: BTreeMap::from([(text("pane_text_scales"), 1.0)]),
        editor_text_scale: 1.0,
        conversation_pane_ids: BTreeSet::from([text("conversation_pane_ids")]),
        pane_read_records: Default::default(),
        pane_completions: Default::default(),
        pane_launches: Default::default(),
        device_switch_opens: Default::default(),
        request_verbs: Default::default(),
        agent_sleep_after_hours: Some(1),
        auto_switch: crate::model::AutoSwitchSettings {
            agents: BTreeSet::from([text("agents")]),
            skipped: BTreeSet::from([text("skipped")]),
        },
        project_issue_sources: BTreeMap::from([(
            text("project_issue_sources"),
            text("project_issue_sources"),
        )]),
        issue_settings: issue_settings_snapshot(),
        conductor_settings: conductor_settings(),
        agent_permissions: BTreeMap::from([(
            text("claude"),
            AgentPermission::Custom {
                text: text("--yolo"),
                options: vec![text("--yolo")],
            },
        )]),
        device_agent_permissions: BTreeMap::from([(
            text("device_agent_permissions"),
            BTreeMap::from([(
                text("claude"),
                AgentPermission::Custom {
                    text: text("--yolo"),
                    options: vec![text("--yolo")],
                },
            )]),
        )]),
        agent_start: agent_start_choice(),
        agent_sleep: Default::default(),
        session_archive: Default::default(),
        waits: Default::default(),
        recent_checkouts: vec![recent_checkout()],
        recent_places: vec![RecentPlace::Pane {
            pane_id: text("pane_id"),
        }],
        operator_tab_names: Default::default(),
        home_retire: Default::default(),
    }
}

fn pair_view_snapshot() -> PairViewSnapshot {
    PairViewSnapshot {
        tab_id: text("tab_id"),
        pane_id: text("pane_id"),
        alone: true,
        shown: 1,
        folded: vec![text("folded")],
    }
}

fn tray_snapshot() -> TraySnapshot {
    TraySnapshot {
        tab_id: text("tab_id"),
        shown: true,
        count: 1,
        floats: true,
        pair: Some(pair_view_snapshot()),
    }
}

fn pair_mode_snapshot() -> PairModeSnapshot {
    PairModeSnapshot {
        on: true,
        ratio: Some(1),
    }
}

fn agent_layout_snapshot() -> AgentLayoutSnapshot {
    AgentLayoutSnapshot {
        group_id: Some(text("group_id")),
        groups: vec![agent_group_snapshot()],
        drafts: vec![text("drafts")],
        start_receipts: vec![agent_start_receipt_snapshot()],
        can_undo_group: true,
        waiting: 1,
        root: Node::Split(Split {
            id: text("s1"),
            axis: SplitAxis::Row,
            ratio: 0.5,
            first: Box::new(agent_area("a1")),
            second: Box::new(agent_area("a2")),
        }),
        active_area: text("active_area"),
        canvases: BTreeMap::from([(text("canvases"), text("canvases"))]),
        limits: view_limits_snapshot(),
        display_count: 1,
    }
}

fn session_draft_snapshot() -> SessionDraftSnapshot {
    SessionDraftSnapshot {
        display_id: text("display_id"),
        tab_id: text("tab_id"),
    }
}

fn session_drafts_snapshot() -> SessionDraftsSnapshot {
    SessionDraftsSnapshot {
        pane_id: text("pane_id"),
        views: vec![session_draft_snapshot()],
    }
}

fn workspace_view_snapshot() -> WorkspaceViewSnapshot {
    WorkspaceViewSnapshot {
        device_id: text("device_id"),
        path: text("path"),
        git: Some(checkout_git_header()),
        open: true,
        tool: Some(Tool::Project),
        explorer: true,
        document_width: Some(1),
        panel_width: Some(1),
        width_request_id: Some(text("width_request_id")),
        lane_called: 1,
        lane_called_side: LaneCallSide::View,
        lane_calls: 1,
        resumed: true,
        tray: tray_snapshot(),
        layout: view_layout_snapshot(),
        pair_mode: pair_mode_snapshot(),
        panes_with_views: vec![text("panes_with_views")],
        agent_layout: Some(agent_layout_snapshot()),
        feedback: Some(view_feedback_snapshot()),
        session_drafts: vec![session_drafts_snapshot()],
    }
}

/// What a window is first told, before anything is known.
fn rest_sections() -> RestSections {
    let options: CoreOptions = serde_json::from_value(json!({
        "schema_version": 2, "node_id": "test-node", "app_state_path": ""
    }))
    .unwrap();
    RestSections::capture(&Snapshot::initial(&options), None, 1)
}

fn observation() -> Observation {
    Observation {
        freshness: Freshness::Fresh,
        read_at_unix_ms: Some(1),
    }
}

fn ci() -> Ci {
    Ci {
        sha: text("sha"),
        state: CiState::Loading,
        observed: Some(observation()),
        url: Some(text("url")),
    }
}

fn checkout_git_header() -> Header {
    Header {
        state: GitState::Loading,
        facts: Some(checkout_git()),
        observed: Some(observation()),
        reason: Some(text("reason")),
        ci: Some(ci()),
        recent_ci: vec![ci()],
        remote: Some(RemoteCheck {
            auto: true,
            observed: Some(observation()),
        }),
        commit_links: vec![CommitLink {
            sha: text("sha"),
            url: text("url"),
        }],
        commit_pages: true,
        catch_up: Some(CatchUpView::Refused { files: 1 }),
    }
}

fn checkout_git() -> CheckoutGit {
    let commit = CheckoutCommit {
        sha: text("sha"),
        subject: text("subject"),
        commit_unix_seconds: 1,
    };
    CheckoutGit {
        recent_commits: vec![commit.clone()],
        head_sha: Some(text("head_sha")),
        branch: Some(text("branch")),
        subject: Some(text("subject")),
        commit_unix_seconds: Some(1),
        changed_files: 1,
        conflicts: 1,
        upstream: Some(text("upstream")),
        upstream_state: text("upstream_state"),
        ahead: Some(1),
        behind: Some(1),
        last_fetch_unix_ms: Some(1),
        origin_url: Some(text("origin_url")),
        incoming_commits: vec![commit],
        unpushed_commits: vec![text("unpushed_commits")],
        commits_unread: Some(text("commits_unread")),
    }
}

fn agent_area(id: &str) -> Node<Tab> {
    Node::Area(Area {
        id: text(id),
        active: Some(text("t1")),
        displays: vec![serde_json::from_value(json!({"id": "t1", "focused": 1})).unwrap()],
    })
}

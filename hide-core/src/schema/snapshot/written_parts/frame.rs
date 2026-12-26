//! What a frame holds beside the larger parts: notices, renames, receipts,
//! sleeping sessions and what a start found.

use std::collections::BTreeMap;

use super::agents::spawn_task;
use super::disk::disk_usage_snapshot;
use super::pulls::{github_status_snapshot, pull_request_snapshot};
use super::suggestions::added_agent_snapshot;
use super::views::view_layout_snapshot;
use super::workspaces::{wait_line, worktree_deletion_gate_snapshot, worktree_snapshot};
use super::{Written, assert_described, text, value};
use crate::agent_sleep::{DormantPhase, SleepCause, SleepId, SleepingSessionSnapshot};
use crate::agent_state::AgentGroup;
use crate::agent_state::notice_table::NoticeKind;
use crate::agent_state::notices::{Alerts, Notice, NoticePlace, Notices, Tile};
use crate::delivery::watch::View;
use crate::model::{
    AgentDefinitionsSnapshot, BrowserAreaScopeRow, BrowserOpenReceiptSnapshot,
    BrowserViewInventoryRow, CheckoutCardSnapshot, CheckoutPaneContext, CopiedDefinitionSnapshot,
    DeskViewSnapshot, DiagnosticSnapshot, EnvironmentStatusSnapshot, FocusedSnapshot,
    HerdrImportRefusedSnapshot, HerdrImportSnapshot, HideAiCheckoutSnapshot, LastErrorSnapshot,
    MissionRenameSnapshot, OperatorFocusAck, OverlayActionSnapshot, OverlaySnapshot,
    PaneMovePreviewPaneSnapshot, PaneMovePreviewPhase, PaneMovePreviewSnapshot,
    ProjectWorktreesSnapshot, RejectedDefinitionSnapshot, RenamePhase, SaveImportFailure,
    SaveImportKind, SaveImportStage, SessionRenameSnapshot, SessionRowSnapshot,
    SessionsProviderFilter, SessionsSnapshot, StartProfilesSnapshot, Surface, TabRenameSnapshot,
};

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("Notices", value(notices())),
        ("Notices", value(Notices::default())),
        ("AgentDefinitions", value(agent_definitions_snapshot())),
        (
            "AgentDefinitions",
            value(AgentDefinitionsSnapshot::default()),
        ),
        ("BrowserAreaScope", value(browser_area_scope_row())),
        ("BrowserOpenReceipt", value(browser_open_receipt_snapshot())),
        ("BrowserViewRow", value(browser_view_inventory_row())),
        ("CheckoutCard", value(checkout_card_snapshot())),
        ("CheckoutCard", value(CheckoutCardSnapshot::default())),
        ("CoreDiagnostic", value(diagnostic_snapshot())),
        ("DeliveryWatch", value(view())),
        ("DeskViewSnapshot", value(desk_view_snapshot())),
        ("EnvironmentStatus", value(environment_status_snapshot())),
        ("HideAiCheckout", value(hide_ai_checkout_snapshot())),
        ("LastError", value(last_error_snapshot())),
        ("MissionRename", value(mission_rename_snapshot())),
        ("SessionRename", value(session_rename_snapshot())),
        ("TabRename", value(tab_rename_snapshot())),
        ("Focused", value(focused_snapshot())),
        ("Overlay", value(overlay_snapshot())),
        ("PaneMovePreview", value(pane_move_preview_snapshot())),
        ("ProjectWorktrees", value(project_worktrees_snapshot())),
        (
            "ProjectWorktrees",
            value(ProjectWorktreesSnapshot::default()),
        ),
        ("SaveImport", value(herdr_import_snapshot())),
        ("Sessions", value(sessions_snapshot())),
        ("Sessions", value(SessionsSnapshot::default())),
        ("SleepingSession", value(sleeping_session_snapshot())),
        ("StartProfiles", value(start_profiles_snapshot())),
        ("SessionsProviderFilter", value(SessionsProviderFilter::All)),
        (
            "SessionsProviderFilter",
            value(SessionsProviderFilter::Agent(hide_session::Agent::Codex)),
        ),
    ]
}

fn tile() -> Tile {
    Tile {
        device: text("device"),
        needs_you: 1,
        done: 1,
    }
}

fn notices() -> Notices {
    Notices {
        items: [
            NoticePlace::Pane {
                device: text("device"),
                pane_id: text("pane_id"),
            },
            NoticePlace::Mission {
                device: text("device"),
                id: text("id"),
            },
            NoticePlace::Automation {
                device: text("device"),
                id: text("id"),
                run: Some(1),
            },
            NoticePlace::Bot {
                device: text("device"),
                bot: Some(text("bot")),
                thread: 1,
            },
            NoticePlace::PeerLine {
                device: text("device"),
                line: text("line"),
                id: text("id"),
            },
            NoticePlace::PeerUpdate {
                device: text("device"),
                peer: text("peer"),
            },
        ]
        .map(|place| Notice {
            kind: NoticeKind::AgentTurn,
            place,
            group: AgentGroup::NeedsYou,
            alerts: Alerts {
                dot: true,
                count: true,
                push: true,
            },
        })
        .into(),
        tiles: vec![tile()],
    }
}

fn rejected_definition_snapshot() -> RejectedDefinitionSnapshot {
    RejectedDefinitionSnapshot {
        file: text("file"),
        path: text("path"),
        reason: text("reason"),
    }
}

fn copied_definition_snapshot() -> CopiedDefinitionSnapshot {
    CopiedDefinitionSnapshot {
        id: text("id"),
        name: text("name"),
        based_on: text("based_on"),
        start: hide_agent_adapter::definition::CopyStart::Starts,
    }
}

fn agent_definitions_snapshot() -> AgentDefinitionsSnapshot {
    AgentDefinitionsSnapshot {
        rejected: vec![rejected_definition_snapshot()],
        unreadable: Some(text("unreadable")),
        copies: vec![copied_definition_snapshot()],
        added: vec![added_agent_snapshot()],
        logos: BTreeMap::from([(text("logos"), text("logos"))]),
        set_aside: vec![text("set_aside")],
        set_aside_total: 1,
    }
}

fn browser_area_scope_row() -> BrowserAreaScopeRow {
    BrowserAreaScopeRow {
        device_id: text("device_id"),
        path: text("path"),
        area_id: text("area_id"),
        incarnation: 1,
    }
}

fn browser_open_receipt_snapshot() -> BrowserOpenReceiptSnapshot {
    BrowserOpenReceiptSnapshot {
        request_id: text("request_id"),
        ok: true,
        message: Some(text("message")),
        device_id: Some(text("device_id")),
        path: Some(text("path")),
        display_id: Some(text("display_id")),
    }
}

fn browser_view_inventory_row() -> BrowserViewInventoryRow {
    BrowserViewInventoryRow {
        device_id: text("device_id"),
        path: text("path"),
        area_id: text("area_id"),
        view_id: text("view_id"),
        tray: Some(text("tray")),
        url: Some(text("url")),
        load: 1,
    }
}

fn checkout_pane_context() -> CheckoutPaneContext {
    CheckoutPaneContext {
        pane_id: text("pane_id"),
        title: text("title"),
        status: text("status"),
        session_id: Some(text("session_id")),
        parent_pane_id: Some(text("parent_pane_id")),
    }
}

fn checkout_card_snapshot() -> CheckoutCardSnapshot {
    CheckoutCardSnapshot {
        checkout_id: Some(text("checkout_id")),
        github: github_status_snapshot(),
        disk: disk_usage_snapshot(),
        disk_measuring: true,
        deletion_gate: Some(worktree_deletion_gate_snapshot()),
        panes: vec![checkout_pane_context()],
    }
}

fn diagnostic_snapshot() -> DiagnosticSnapshot {
    DiagnosticSnapshot {
        kind: text("kind"),
        message: text("message"),
        occurred_at: 1,
    }
}

fn view() -> View {
    View {
        id: text("id"),
        parent_pane_id: text("parent_pane_id"),
        target_pane_id: text("target_pane_id"),
        warning_count: 1,
        first_warning_at_unix_ms: Some(1),
        last_activity_at_unix_ms: 1,
    }
}

fn desk_view_snapshot() -> DeskViewSnapshot {
    DeskViewSnapshot {
        device_id: text("device_id"),
        path: text("path"),
        thread: Some(1),
        layout: view_layout_snapshot(),
        opened: 1,
        in_front_since: 1,
    }
}

fn environment_status_snapshot() -> EnvironmentStatusSnapshot {
    EnvironmentStatusSnapshot {
        key: text("key"),
        required: true,
        format: text("format"),
        state: text("state"),
        absent_behavior: text("absent_behavior"),
        message: text("message"),
    }
}

fn hide_ai_checkout_snapshot() -> HideAiCheckoutSnapshot {
    HideAiCheckoutSnapshot {
        device_id: text("device_id"),
        path: text("path"),
        task: Some(spawn_task()),
        tool: Some(text("tool")),
    }
}

fn last_error_snapshot() -> LastErrorSnapshot {
    LastErrorSnapshot {
        kind: text("kind"),
        message: text("message"),
        retryable: true,
        occurred_at: 1,
        request_id: Some(text("request_id")),
        confirm: Some(text("confirm")),
        home: true,
        pane_id: Some(text("pane_id")),
    }
}

fn mission_rename_snapshot() -> MissionRenameSnapshot {
    MissionRenameSnapshot {
        request_id: text("request_id"),
        phase: RenamePhase::Pending,
        reason: Some(text("reason")),
    }
}

fn session_rename_snapshot() -> SessionRenameSnapshot {
    SessionRenameSnapshot {
        request_id: text("request_id"),
        phase: RenamePhase::Pending,
    }
}

fn tab_rename_snapshot() -> TabRenameSnapshot {
    TabRenameSnapshot {
        request_id: text("request_id"),
        tab_id: text("tab_id"),
        label: text("label"),
        phase: RenamePhase::Pending,
    }
}

fn operator_focus_ack() -> OperatorFocusAck {
    OperatorFocusAck {
        client_id: text("client_id"),
        sequence: 1,
    }
}

fn focused_snapshot() -> FocusedSnapshot {
    FocusedSnapshot {
        surface: Surface::Sidebar,
        pane_id: Some(text("pane_id")),
        operator_focus: vec![operator_focus_ack()],
    }
}

fn overlay_action_snapshot() -> OverlayActionSnapshot {
    OverlayActionSnapshot {
        id: text("id"),
        label: text("label"),
        destructive: true,
    }
}

fn overlay_snapshot() -> OverlaySnapshot {
    OverlaySnapshot {
        kind: Some(text("kind")),
        title: Some(text("title")),
        message: Some(text("message")),
        actions: vec![overlay_action_snapshot()],
    }
}

fn pane_move_preview_pane_snapshot() -> PaneMovePreviewPaneSnapshot {
    PaneMovePreviewPaneSnapshot {
        pane_id: text("pane_id"),
        text: text("text"),
    }
}

fn pane_move_preview_snapshot() -> PaneMovePreviewSnapshot {
    PaneMovePreviewSnapshot {
        request_id: text("request_id"),
        tab_id: text("tab_id"),
        phase: PaneMovePreviewPhase::Preparing,
        panes: vec![pane_move_preview_pane_snapshot()],
        message: Some(text("message")),
    }
}

fn project_worktrees_snapshot() -> ProjectWorktreesSnapshot {
    ProjectWorktreesSnapshot {
        github: github_status_snapshot(),
        pull_requests: vec![pull_request_snapshot()],
        pull_request_window: text("pull_request_window"),
        shared_git_path: Some(text("shared_git_path")),
        shared_git_disk: disk_usage_snapshot(),
        disk_total_bytes: Some(1),
        disk_confirmed_bytes: Some(1),
        linked_disk_bytes: Some(1),
        disk_unavailable_reason: Some(text("disk_unavailable_reason")),
        base_branch: Some(text("base_branch")),
        base_source: text("base_source"),
        base_branch_fallback: Some(text("base_branch_fallback")),
        root_path: text("root_path"),
        default_branch: Some(text("default_branch")),
        branches: vec![text("branches")],
        worktrees: vec![worktree_snapshot()],
        unavailable_reason: Some(text("unavailable_reason")),
        repository: Default::default(),
        origin_url: Default::default(),
    }
}

fn herdr_import_refused_snapshot() -> HerdrImportRefusedSnapshot {
    HerdrImportRefusedSnapshot {
        label: text("label"),
        reason: text("reason"),
    }
}

fn herdr_import_snapshot() -> HerdrImportSnapshot {
    HerdrImportSnapshot {
        kind: SaveImportKind::Import,
        stage: SaveImportStage::Offered,
        workspaces: 1,
        tabs: 1,
        agents: 1,
        waiting: 1,
        herdr_running: true,
        failure: Some(SaveImportFailure::Unreadable),
        reason: Some(text("reason")),
        refused: vec![herdr_import_refused_snapshot()],
        device: Some(text("device")),
    }
}

fn session_row_snapshot() -> SessionRowSnapshot {
    SessionRowSnapshot {
        id: text("id"),
        provider: text("provider"),
        provider_label: text("provider_label"),
        locator: text("locator"),
        checkout_path: text("checkout_path"),
        first_human_request: Some(text("first_human_request")),
        started_at_unix_ms: Some(1),
        updated_at_unix_ms: 1,
        title: Some(text("title")),
        unavailable_reason: Some(text("unavailable_reason")),
        account: Default::default(),
    }
}

fn sessions_snapshot() -> SessionsSnapshot {
    SessionsSnapshot {
        project_id: Some(text("project_id")),
        checkout_path: Some(text("checkout_path")),
        provider_filter: SessionsProviderFilter::Agent(hide_session::Agent::Codex),
        query: text("query"),
        loading: true,
        unavailable_reason: Some(text("unavailable_reason")),
        rows: vec![session_row_snapshot()],
        total_session_count: 1,
    }
}

fn sleeping_session_snapshot() -> SleepingSessionSnapshot {
    SleepingSessionSnapshot {
        sleep_id: SleepId::new().unwrap(),
        node_id: text("node_id"),
        session_id: text("session_id"),
        checkout_path: text("checkout_path"),
        kind: text("kind"),
        identity_label: text("identity_label"),
        phase: DormantPhase::SavingClose,
        since_unix_ms: 1,
        reason: Some(text("reason")),
        group: "group",
        wake_available: true,
        checking: true,
        cause: Some(SleepCause::MemoryPressure),
        wait: Some(wait_line()),
    }
}

fn start_profiles_snapshot() -> StartProfilesSnapshot {
    StartProfilesSnapshot {
        device_id: text("device_id"),
        root: text("root"),
        profiles: BTreeMap::from([(text("profiles"), text("profiles"))]),
    }
}

//! Devices, paired machines and what each tells.

use hide_node_link::device::{ShownSignIn, SignInWait};
use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use super::agents::sidebar_agent_snapshot;
use super::kit::kit_snapshot;
use super::suggestions::wsl_distribution_snapshot;
use super::workspaces::{scope, workspace_snapshot};
use super::{Written, assert_described, text, value};
use crate::guest_panes::{GuestPane, GuestPanes};
use crate::missions::{MissionScope, Strength};
use crate::model::{
    ColorTheme, DeviceCatalogRefusal, DeviceCatalogSnapshot, DeviceCatalogState,
    DeviceHostSnapshot, DeviceHostState, DeviceProblem, DeviceSnapshot, DeviceSwitchStep,
    DeviceTestSnapshot, DeviceTestStageSnapshot, HostConsentState, RemoteFileEntrySnapshot,
    RemoteFileListSnapshot, RemotePaneLayoutFrame, RemotePaneLayoutSnapshot, RemoteSessionSnapshot,
    RemoteStatusSnapshot, SshHostSnapshot, SshHostsSnapshot, SshHostsState, ThemePreference,
    WslListingProblem,
};
use crate::peer_machines::{
    OwnUpdates, PeerHide, PeerMachine, PeerOpenedBy, PeerOpens, PeerPath, PeerReason, PeerSsh,
    PeerSshBlocked, PeerTakes, PeerUpdate,
};
use crate::peer_work::PeerWork;
use crate::settings_copy::{
    AgentOn, AiItem, Appearance, CopyRow, CopyState, FollowUp, HideAi, IssueLink, Item, Labs,
    Mission, Model, NotCopied, Outcome, Profile, RowFailure, Settings, SettingsCopy, SleepAfter,
    StoreItem,
};
use hide_kit::store::{ItemKind, StoreRefusalCause};
use hide_node_link::device::SshHostProblem;
use hide_peer_protocol::told::{Told, WorkLine, WorkRow};

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("Device", value(device_snapshot())),
        ("Peer", value(peer_machine())),
        ("OwnUpdates", value(own_updates())),
        ("GuestPanes", value(guest_panes())),
        ("PeerWork", value(peer_work())),
        ("RemoteStatus", value(remote_status_snapshot())),
        ("SshHosts", value(ssh_hosts_snapshot())),
        ("SettingsCopy", value(settings_copy())),
        (
            "SettingsCopyFollowUp",
            value(FollowUp::AgentSignIn {
                agent: text("agent"),
            }),
        ),
        (
            "SettingsCopyFollowUp",
            value(FollowUp::ProfileVariable {
                agent: text("agent"),
                profile: text("profile"),
                variable: text("variable"),
            }),
        ),
        (
            "SettingsCopyFollowUp",
            value(FollowUp::CodeHostSignIn {
                host: text("host"),
                command: text("command"),
            }),
        ),
        (
            "SettingsCopyFollowUp",
            value(FollowUp::McpKey {
                server: text("server"),
                key: text("key"),
            }),
        ),
    ]
}

fn device_test_stage_snapshot() -> DeviceTestStageSnapshot {
    DeviceTestStageSnapshot {
        stage: text("stage"),
        state: text("state"),
        detail: text("detail"),
    }
}

fn device_test_snapshot() -> DeviceTestSnapshot {
    DeviceTestSnapshot {
        state: text("state"),
        checked_at_unix_ms: Some(1),
        stages: vec![device_test_stage_snapshot()],
    }
}

fn device_host_snapshot() -> DeviceHostSnapshot {
    DeviceHostSnapshot {
        consent: HostConsentState::ThisMachine,
        helper_root: Some(text("helper_root")),
        cli_dir: Some(text("cli_dir")),
        contract: 1,
        bound_identity: Some(text("bound_identity")),
        granted_at_unix_ms: Some(1),
        state: DeviceHostState::Ready,
        message: Some(text("message")),
        platform: Some(text("platform")),
        helper_path: Some(text("helper_path")),
        windows_drives: Some(text("windows_drives")),
    }
}

fn device_snapshot() -> DeviceSnapshot {
    DeviceSnapshot {
        agent_scope: scope(),
        id: text("id"),
        label: Some(text("label")),
        kind: text("kind"),
        state: text("state"),
        message: Some(text("message")),
        problem: Some(DeviceProblem::SignInNeeded),
        sign_in: Some(ShownSignIn::new(
            1,
            SignInWait::Touch {
                prompt: text("prompt"),
            },
        )),
        ssh_alias: Some(text("ssh_alias")),
        wsl_distro: Some(text("wsl_distro")),
        agent_count: 1,
        test: Some(device_test_snapshot()),
        host: device_host_snapshot(),
        kit: kit_snapshot(),
        machine_name: Some(text("machine_name")),
        dials_in: true,
        peer_key: Some(text("peer_key")),
        not_carried: Some(1),
        switch_step: Some(DeviceSwitchStep::Checking),
        switched: true,
    }
}

fn peer_hide() -> PeerHide {
    PeerHide {
        version: text("version"),
        older: true,
        takes: PeerTakes::Auto,
        auto_match: true,
        tells: true,
    }
}

fn peer_ssh() -> PeerSsh {
    PeerSsh {
        blocked: PeerSshBlocked::SignIn,
    }
}

fn peer_machine() -> PeerMachine {
    PeerMachine {
        key: text("key"),
        device_id: text("device_id"),
        name: text("name"),
        named: true,
        system: Some(text("system")),
        opens: Some(PeerOpens::Confirming),
        opened_by: Some(PeerOpenedBy::Active),
        connected: true,
        settings_copy: true,
        usage_days: true,
        agent_catalog: true,
        project_kind: true,
        bot_talk: true,
        bot_asks: true,
        path: Some(PeerPath::Direct),
        reason: Some(PeerReason::RelayUnreachable),
        update: Some(PeerUpdate::Here),
        hide: Some(peer_hide()),
        wsl: Some(text("wsl")),
        helper_device: Some(text("helper_device")),
        ssh: Some(peer_ssh()),
    }
}

fn own_updates() -> OwnUpdates {
    OwnUpdates {
        takes: PeerTakes::Auto,
        auto_match: true,
    }
}

fn guest_pane() -> GuestPane {
    GuestPane {
        id: text("id"),
        pane: text("pane"),
        since_unix_ms: 1,
        folder: Some(text("folder")),
        name: Some(text("name")),
        branch: Some(text("branch")),
        mark: Some(text("mark")),
        agent: Some(text("agent")),
    }
}

fn guest_panes() -> GuestPanes {
    GuestPanes {
        device_id: text("device_id"),
        key: text("key"),
        panes: vec![guest_pane()],
    }
}

fn work_row() -> WorkRow {
    WorkRow {
        id: text("id"),
        group: text("group"),
        title: text("title"),
        agent_kind: text("agent_kind"),
        place: Some(text("place")),
        mark: text("mark"),
        status_code: text("status_code"),
        detail: Some(text("detail")),
        read: true,
        changed_at_unix_ms: Some(1),
        request_since_unix_ms: Some(1),
        standing: Some(text("standing")),
        line: Some(json!({"any": 1})),
        turn: Some(json!({"any": 1})),
        ask: Some(json!({"any": 1})),
        wait: Some(text("wait")),
        wait_count: 1,
        wait_subagents: 1,
        background_left: 1,
        children_left: 1,
        subagents_left: 1,
        asks_behind: 1,
    }
}

fn work_line() -> WorkLine {
    WorkLine {
        kind: text("kind"),
        id: text("id"),
        title: text("title"),
        detail: Some(text("detail")),
        changed_at_unix_ms: Some(1),
        place: Some(text("place")),
        mission: Some(json!({"any": 1})),
        ask: Some(json!({"any": 1})),
        mark: Some(text("mark")),
        reply: Some(json!({"any": 1})),
        run: Some(json!({"any": 1})),
    }
}

fn told() -> Told {
    Told {
        needs_you: 1,
        done: 1,
        rows: vec![work_row()],
        lines_needs_you: 1,
        lines: vec![work_line()],
        lines_done: 1,
        done_lines: vec![work_line()],
    }
}

fn peer_work() -> PeerWork {
    PeerWork {
        device_id: text("device_id"),
        key: text("key"),
        told: told(),
    }
}

fn remote_pane_layout_frame() -> RemotePaneLayoutFrame {
    RemotePaneLayoutFrame {
        pane_id: text("pane_id"),
        x: 1.0,
        y: 1.0,
        width: 1.0,
        height: 1.0,
    }
}

fn remote_pane_layout_snapshot() -> RemotePaneLayoutSnapshot {
    RemotePaneLayoutSnapshot {
        workspace_id: text("workspace_id"),
        tab_id: text("tab_id"),
        focused_pane_id: text("focused_pane_id"),
        zoomed: true,
        frames: vec![remote_pane_layout_frame()],
    }
}

fn remote_session_snapshot() -> RemoteSessionSnapshot {
    RemoteSessionSnapshot {
        workspaces: vec![workspace_snapshot()],
        agents: vec![sidebar_agent_snapshot()],
        active_tab_ids: BTreeMap::from([(text("active_tab_ids"), text("active_tab_ids"))]),
        focused_workspace_id: Some(text("focused_workspace_id")),
        focused_checkout_id: Some(text("focused_checkout_id")),
        focused_tab_id: Some(text("focused_tab_id")),
        focused_pane_id: Some(text("focused_pane_id")),
        pane_layouts: vec![remote_pane_layout_snapshot()],
        pane_hook_tokens: Default::default(),
        issue_tokens: Default::default(),
        issue_links: Default::default(),
    }
}

fn remote_file_entry_snapshot() -> RemoteFileEntrySnapshot {
    RemoteFileEntrySnapshot {
        path: text("path"),
        name: text("name"),
        is_directory: true,
    }
}

fn remote_file_list_snapshot() -> RemoteFileListSnapshot {
    RemoteFileListSnapshot {
        root_path: Some(text("root_path")),
        state: text("state"),
        entries: vec![remote_file_entry_snapshot()],
        message: Some(text("message")),
        generation: 1,
    }
}

fn device_catalog_refusal() -> DeviceCatalogRefusal {
    DeviceCatalogRefusal {
        path: text("path"),
        message: text("message"),
    }
}

fn device_catalog_snapshot() -> DeviceCatalogSnapshot {
    DeviceCatalogSnapshot {
        state: DeviceCatalogState::Resolving,
        refused: vec![device_catalog_refusal()],
    }
}

fn remote_status_snapshot() -> RemoteStatusSnapshot {
    RemoteStatusSnapshot {
        target_id: text("target_id"),
        state: text("state"),
        message: Some(text("message")),
        session: Some(remote_session_snapshot()),
        files: remote_file_list_snapshot(),
        catalog: device_catalog_snapshot(),
        unreachable_since_unix_ms: Some(1),
    }
}

fn ssh_host_snapshot() -> SshHostSnapshot {
    SshHostSnapshot {
        alias: text("alias"),
        address: Some(text("address")),
        added_as: Some(text("added_as")),
        problem: Some(SshHostProblem::SshMissing),
    }
}

fn ssh_hosts_snapshot() -> SshHostsSnapshot {
    SshHostsSnapshot {
        state: SshHostsState::Idle,
        hosts: vec![ssh_host_snapshot()],
        truncated: true,
        wsl: vec![wsl_distribution_snapshot()],
        wsl_problem: Some(WslListingProblem::Unreadable),
    }
}

fn appearance() -> Appearance {
    Appearance {
        color_theme: ColorTheme::Hide,
        theme: ThemePreference::System,
        accent_hex: text("accent_hex"),
        font_size: 1.0,
        terminal_font_size: 1.0,
        terminal_font_family: text("terminal_font_family"),
        rail_counts_shown: true,
    }
}

fn mission() -> Mission {
    Mission {
        concurrency: 1,
        default_scope: MissionScope::Pr,
        clean_merged: true,
        default_strength: Strength::Fast,
    }
}

fn model() -> Model {
    Model {
        agent: text("agent"),
        profile: Some(text("profile")),
        model: Some(text("model")),
        effort: Some(text("effort")),
        purpose: text("purpose"),
    }
}

fn ai_item() -> AiItem {
    AiItem {
        agent: text("agent"),
        profile: Some(text("profile")),
        model: text("model"),
    }
}

fn hide_ai() -> HideAi {
    HideAi {
        enabled: true,
        runs_on: Some(ai_item()),
        fallback: vec![ai_item()],
    }
}

fn sleep_after() -> SleepAfter {
    SleepAfter { hours: Some(1) }
}

fn issue_link() -> IssueLink {
    IssueLink {
        closes_instruction: true,
    }
}

fn labs() -> Labs {
    Labs { desk: true }
}

fn store_item() -> StoreItem {
    StoreItem {
        kind: ItemKind::Skill,
        name: text("name"),
        source: super::store::git(),
        on: true,
        off_for: BTreeSet::from([text("off_for")]),
        digest: text("digest"),
    }
}

fn agent_on() -> AgentOn {
    AgentOn {
        agent: text("agent"),
        on: true,
    }
}

fn profile() -> Profile {
    Profile {
        agent: text("agent"),
        name: text("name"),
        account: Some(text("account")),
        program: Some(text("program")),
        variables: vec![text("variables")],
    }
}

fn settings() -> Settings {
    Settings {
        appearance: Some(appearance()),
        mission: Some(mission()),
        models: Some(vec![model()]),
        hide_ai: Some(hide_ai()),
        sleep_after: Some(sleep_after()),
        issue_link: Some(issue_link()),
        labs: Some(labs()),
        skills: Some(vec![store_item()]),
        agents: Some(vec![agent_on()]),
        profiles: Some(vec![profile()]),
    }
}

fn not_copied() -> NotCopied {
    NotCopied {
        kind: ItemKind::Skill,
        name: text("name"),
        cause: StoreRefusalCause::NotFound,
    }
}

fn copy_row() -> CopyRow {
    CopyRow {
        item: Item::Appearance,
        same: true,
        outcome: Some(Outcome::Copied),
        not_installed: vec![text("not_installed")],
        not_copied: vec![not_copied()],
        failure: Some(RowFailure::ConnectionEnded),
    }
}

fn settings_copy() -> SettingsCopy {
    SettingsCopy {
        state: CopyState::Asking,
        from: Some(settings()),
        rows: vec![copy_row()],
        follow_ups: vec![FollowUp::AgentSignIn {
            agent: text("agent"),
        }],
        applying: Default::default(),
    }
}

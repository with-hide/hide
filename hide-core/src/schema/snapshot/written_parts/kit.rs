//! The install kit, agent profiles and the first run.

use std::collections::BTreeMap;

use super::store::report;
use super::{Written, assert_described, text, value};
use crate::agent_profiles::{AnswerState, InUse, ProfileAnswer};
use crate::model::{
    AccountSignInSnapshot, AccountSignInState, CodexDaemonOffSnapshot, FirstRun, FirstRunChoices,
    FirstRunProjectForm, FirstRunStep, FirstRunWay, KitAgentSnapshot, KitCheckFailure,
    KitComponentSnapshot, KitFeatureSnapshot, KitPieceSnapshot, KitProblemSnapshot,
    KitRefusalSnapshot, KitSnapshot, KitUnavailable, MachineProfileRefusal, MachineProfileSnapshot,
    MachineProfilesSnapshot, MachineProfilesState, ProfileInstall, ProfileSnapshot,
    ProfilesSnapshot, ProfilesState, ScreenIntro, SignInElsewhere, StoreCellRef,
};
use hide_agent_adapter::Feature;
use hide_agent_hooks::state_folder::StateVariable;
use hide_kit::AgentUpdate;
use hide_kit::RefusalCause;
use hide_kit::agents::Availability;
use hide_kit::{CodexDaemonOffFailure, ComponentId, ComponentState};
use hide_kit::{PartCause, PartWhy};
use hide_node_link::profiles::{AccountWho, ProfileField, ProfileLogin, ProfileReason};

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("Kit", value(kit_snapshot())),
        ("Kit", value(KitSnapshot::default())),
        ("AgentProfileAnswer", value(profile_answer())),
        ("AccountSignIn", value(account_sign_in())),
        ("FirstRun", value(first_run())),
        ("FirstRunChoices", value(first_run_choices())),
        ("FirstRunChoices", value(FirstRunChoices::default())),
        ("FirstRunProjectForm", value(first_run_project_form())),
        ("FirstRunProjectForm", value(FirstRunProjectForm::default())),
        ("ScreenIntro", value(ScreenIntro::Factory)),
        ("MachineProfiles", value(machine_profiles_snapshot())),
        ("CodexDaemonOff", value(CodexDaemonOffSnapshot::Pending)),
        ("CodexDaemonOff", value(CodexDaemonOffSnapshot::Done)),
        (
            "CodexDaemonOff",
            value(CodexDaemonOffSnapshot::Failed {
                reason: CodexDaemonOffFailure::CodexMissing,
            }),
        ),
    ]
}

fn part_why() -> PartWhy {
    PartWhy {
        cause: PartCause::TakenOut,
        value: Some(text("value")),
    }
}

fn kit_component_snapshot() -> KitComponentSnapshot {
    KitComponentSnapshot {
        id: ComponentId::Cli,
        label: text("label"),
        state: ComponentState::Installed,
        why: Some(part_why()),
        location: Some(text("location")),
        repairs: true,
    }
}

fn kit_piece_snapshot() -> KitPieceSnapshot {
    KitPieceSnapshot {
        state: ComponentState::Installed,
        why: Some(part_why()),
        location: Some(text("location")),
        settings: Some(text("settings")),
        repairs: true,
    }
}

fn kit_feature_snapshot() -> KitFeatureSnapshot {
    KitFeatureSnapshot {
        id: Feature::Skill,
        supported: true,
    }
}

pub(super) fn agent_update() -> AgentUpdate {
    AgentUpdate {
        installed: text("installed"),
        minimum: text("minimum"),
        path: text("path"),
        command: Some(text("command")),
    }
}

fn kit_agent_snapshot() -> KitAgentSnapshot {
    KitAgentSnapshot {
        id: text("id"),
        label: text("label"),
        availability: Availability::Available,
        enabled: true,
        chosen: true,
        skill: kit_piece_snapshot(),
        hook: Some(kit_piece_snapshot()),
        partial: true,
        features: vec![kit_feature_snapshot()],
        sessions: Some(1),
        update: Some(agent_update()),
        doc_url: text("doc_url"),
    }
}

fn kit_problem_snapshot() -> KitProblemSnapshot {
    KitProblemSnapshot {
        label: text("label"),
        state: ComponentState::Installed,
        why: Some(part_why()),
    }
}

fn kit_refusal_snapshot() -> KitRefusalSnapshot {
    KitRefusalSnapshot {
        cause: RefusalCause::Unsafe,
        path: Some(text("path")),
        variable: Some(StateVariable::HideStateDir),
        stop: Some(text("stop")),
    }
}

fn profile_snapshot() -> ProfileSnapshot {
    ProfileSnapshot {
        id: text("id"),
        kind: text("kind"),
        name: text("name"),
        account: Some(text("account")),
        program: Some(text("program")),
        env_keys: vec![text("env_keys")],
        empty_env_keys: Default::default(),
        version: 1,
        install: Some(ProfileInstall::Default),
        folder: Some(text("folder")),
        hook: Some(kit_piece_snapshot()),
        skill: Some(kit_piece_snapshot()),
        login: Some(ProfileLogin::SignedIn),
        wrapper_folder: true,
        startable: true,
        account_key: Default::default(),
        account_variables: Default::default(),
        program_words: Default::default(),
        shares: true,
    }
}

fn profiles_snapshot() -> ProfilesSnapshot {
    ProfilesSnapshot {
        state: ProfilesState::Listed,
        version: 1,
        profiles: vec![profile_snapshot()],
        defaults: BTreeMap::from([(text("defaults"), text("defaults"))]),
        who: BTreeMap::from([(
            text("who"),
            BTreeMap::from([(
                text("who"),
                AccountWho {
                    name: text("name"),
                    same_as: Some(text("same_as")),
                },
            )]),
        )]),
    }
}

fn store_cell_ref() -> StoreCellRef {
    StoreCellRef {
        item: text("item"),
        column: text("column"),
    }
}

pub(super) fn kit_snapshot() -> KitSnapshot {
    KitSnapshot {
        unavailable: Some(KitUnavailable::Standalone),
        busy: true,
        components: vec![kit_component_snapshot()],
        agents: vec![kit_agent_snapshot()],
        offers_reinstall: true,
        problems: vec![kit_problem_snapshot()],
        shares_account_with: Some(text("shares_account_with")),
        codex_daemon: Some(true),
        codex_daemon_on: Some(true),
        codex_daemon_running: Default::default(),
        codex_daemon_unreadable: Default::default(),
        codex_capability_unread: Default::default(),
        codex_daemon_off: Some(CodexDaemonOffSnapshot::Failed {
            reason: CodexDaemonOffFailure::CodexMissing,
        }),
        checking: true,
        check_failed: Some(KitCheckFailure::ReadFailed),
        refused: Some(kit_refusal_snapshot()),
        profiles: Some(profiles_snapshot()),
        store: Some(report()),
        store_new_session: vec![store_cell_ref()],
        added_off: Default::default(),
    }
}

fn in_use() -> InUse {
    InUse {
        pane_id: text("pane_id"),
        title: text("title"),
        place: text("place"),
        asleep: true,
        starting: true,
    }
}

fn profile_answer() -> ProfileAnswer {
    ProfileAnswer {
        request_id: text("request_id"),
        device_id: text("device_id"),
        state: AnswerState::Pending,
        code: Some(text("code")),
        field: Some(ProfileField::Kind),
        env_key: Some(text("env_key")),
        text: Some(text("text")),
        reason: Some(ProfileReason::KindUnknown),
        limit: Some(1),
        in_use: vec![in_use()],
        projects: vec![text("projects")],
        candidates: 1,
        hide_ai: true,
        values: Some(vec![(text("values"), text("values"))]),
        added: Some(text("added")),
    }
}

fn account_sign_in() -> AccountSignInSnapshot {
    AccountSignInSnapshot {
        request_id: text("request_id"),
        device_id: text("device_id"),
        agent: text("agent"),
        state: AccountSignInState::Waiting,
        address: Some(text("address")),
        elsewhere: Some(SignInElsewhere::PasteCode),
        page_code: Some(text("page_code")),
        folder: Some(text("folder")),
        who: Some(text("who")),
        profile: Some(text("profile")),
        code: Some(text("code")),
    }
}

pub(super) fn first_run() -> FirstRun {
    FirstRun {
        version: 1,
        step: FirstRunStep::Agents,
    }
}

fn first_run_project_form() -> FirstRunProjectForm {
    FirstRunProjectForm {
        view: text("view"),
        url: text("url"),
        parent: text("parent"),
        name: text("name"),
    }
}

pub(super) fn first_run_choices() -> FirstRunChoices {
    FirstRunChoices {
        agents: Some(vec![text("agents")]),
        devices: Some(vec![text("devices")]),
        project_device: Some(text("project_device")),
        project_form: first_run_project_form(),
        notifications_answered: true,
        way: Some(FirstRunWay::Terminal),
    }
}

fn machine_profile_snapshot() -> MachineProfileSnapshot {
    MachineProfileSnapshot {
        id: text("id"),
        label: text("label"),
        target: text("target"),
        ssh_host: Some(text("ssh_host")),
        address: Some(text("address")),
        wsl_distro: Some(text("wsl_distro")),
        added_as: Some(text("added_as")),
        problem: Some(text("problem")),
        device_id: Some(text("device_id")),
        connect_state: text("connect_state"),
        connect_refusal: Some(MachineProfileRefusal::NoConsent),
    }
}

fn machine_profiles_snapshot() -> MachineProfilesSnapshot {
    MachineProfilesSnapshot {
        state: MachineProfilesState::Idle,
        error: Some(text("error")),
        profiles: vec![machine_profile_snapshot()],
        truncated: true,
    }
}

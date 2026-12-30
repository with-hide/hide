//! A machine's agent profiles as Settings › Agents and `hide agent profile`
//! change them, and the profile a new start picks (PRD agent-profiles
//! B11, B14-B16, B27, B28).

use super::*;
use crate::agent_profiles::{self as profiles, AnswerState, ProfileCommand};
use crate::launch::LaunchProfile;
use crate::model::{ProfileSnapshot, ProfilesSnapshot, ProfilesState};
use hide_agent_adapter::{AccountKey, ProfileId};

const ROOT: &str = "/fixture/blog";

fn profile(id: &str, kind: &str, name: &str) -> ProfileSnapshot {
    ProfileSnapshot {
        id: id.to_owned(),
        kind: kind.to_owned(),
        name: name.to_owned(),
        account: Some(format!("/home/me/accounts/{name}")),
        program: None,
        env_keys: Vec::new(),
        empty_env_keys: Vec::new(),
        version: 1,
        program_words: false,
        shares: false,
        install: None,
        folder: None,
        hook: None,
        skill: None,
        login: None,
        wrapper_folder: false,
        startable: true,
        account_key: Some(hide_agent_adapter::AccountKey::Folder(format!(
            "/home/me/accounts/{name}"
        ))),
        account_variables: Vec::new(),
    }
}

/// A runtime whose own machine lists Claude's `work` and `side` and Codex's
/// `team`, with `side` Claude's default there.
fn listed() -> Runtime {
    let mut runtime = runtime();
    let node = runtime.node.to_string();
    let mut kit = runtime.kit_state(&node);
    kit.profiles = Some(ProfilesSnapshot {
        state: ProfilesState::Listed,
        version: 3,
        profiles: vec![
            profile("p-work", "claude-code", "work"),
            profile("p-side", "claude-code", "side"),
            profile("p-team", "codex", "team"),
        ],
        defaults: [("claude-code".to_owned(), "p-side".to_owned())].into(),
        who: Default::default(),
    });
    runtime.kit_states.insert(node, kit);
    runtime
}

/// The project at `ROOT` starts Claude with `profile`.
fn project_default(runtime: &mut Runtime, profile: &str) {
    let node = runtime.node.to_string();
    let mut record = crate::project_settings::ProjectSettings::new(&node, ROOT);
    record.name = Some("blog".to_owned());
    record
        .agent_profiles
        .insert("claude-code".to_owned(), profile.to_owned());
    runtime
        .snapshot
        .ui_state
        .project_settings
        .insert(crate::project_settings::key(&node, ROOT), record);
}

/// A Claude agent running in `pane` with the profile `id`, as its pane's
/// launch record says.
fn running(runtime: &mut Runtime, pane: &str, id: &str, title: &str) {
    let mut row = project_agents(
        serde_json::from_value(serde_json::json!({"agents": [
            {"pane_id": pane, "agent": "claude", "agent_status": "working", "state_change_seq": 1}
        ]}))
        .unwrap(),
    )
    .agents
    .remove(0);
    row.started_name = Some(format!("{pane}-agent"));
    row.identity_label = title.to_owned();
    row.workspace_label = "blog".to_owned();
    runtime.snapshot.navigator.agents.push(row);
    runtime.snapshot.ui_state.pane_launches.insert(
        pane.to_owned(),
        crate::model::PaneLaunch {
            pending: false,
            start: 0,
            kind: "claude".to_owned(),
            name: format!("{pane}-agent"),
            choice: Default::default(),
            session: None,
            profile: Some(LaunchProfile {
                id: ProfileId(id.to_owned()),
                name: id.to_owned(),
                account: AccountKey::Folder(format!("/home/me/accounts/{id}")),
            }),
        },
    );
}

fn change(runtime: &mut Runtime, request: &str, change: serde_json::Value) {
    let node = runtime.node.to_string();
    assert!(
        runtime.dispatch_json(
            &serde_json::to_vec(&serde_json::json!({
                "schema_version": SCHEMA_VERSION,
                "kind": "agent_profile_change",
                "payload": {"device_id": node, "request_id": request, "change": change},
            }))
            .unwrap()
        )
    );
}

fn answer(runtime: &Runtime) -> &profiles::ProfileAnswer {
    runtime
        .snapshot
        .status
        .agent_profile_answer
        .as_ref()
        .unwrap()
}

#[test]
fn a_new_start_takes_the_chosen_profile_then_the_projects_then_the_agents_default() {
    let mut runtime = listed();
    let node = runtime.node.to_string();
    let start = |runtime: &Runtime, root: Option<&str>, chosen: Option<&str>| {
        runtime
            .new_start_profile(&node, Some("claude"), root, chosen)
            .map(|profile| profile.map(|(id, _)| id.0))
    };
    // No project choice: the agent's default on the machine (B28).
    assert_eq!(start(&runtime, Some(ROOT), None), Ok(Some("p-side".into())));
    project_default(&mut runtime, "p-work");
    // The project's choice wins over the agent's default (B15).
    assert_eq!(start(&runtime, Some(ROOT), None), Ok(Some("p-work".into())));
    // Another project keeps the agent's default.
    assert_eq!(
        start(&runtime, Some("/fixture/other"), None),
        Ok(Some("p-side".into()))
    );
    // The start panel's choice wins over both (B14), the built-in one too.
    assert_eq!(
        start(&runtime, Some(ROOT), Some("p-side")),
        Ok(Some("p-side".into()))
    );
    assert_eq!(start(&runtime, Some(ROOT), Some("default")), Ok(None));
    // A choice the machine does not list, or another agent's, is refused.
    assert!(start(&runtime, Some(ROOT), Some("p-gone")).is_err());
    assert!(start(&runtime, Some(ROOT), Some("p-team")).is_err());
    // A project that names the built-in default starts it, though the agent's
    // default is `side` (D-31).
    project_default(&mut runtime, "default");
    assert_eq!(start(&runtime, Some(ROOT), None), Ok(None));
    // A project's choice the machine no longer lists falls through to the
    // agent's default.
    project_default(&mut runtime, "p-gone");
    assert_eq!(start(&runtime, Some(ROOT), None), Ok(Some("p-side".into())));
    // A start of no agent has no profile.
    assert_eq!(
        runtime.new_start_profile(&node, None, Some(ROOT), None),
        Ok(None)
    );
}

#[test]
fn a_removal_is_refused_while_an_agent_runs_with_the_profile_and_names_the_projects_otherwise() {
    let mut runtime = listed();
    project_default(&mut runtime, "p-work");
    running(&mut runtime, "w1:p1", "p-work", "fix-bell");
    change(
        &mut runtime,
        "check-1",
        serde_json::json!({"op": "remove_check", "id": "p-work"}),
    );
    let checked = answer(&runtime);
    assert_eq!(checked.state, AnswerState::Done);
    assert_eq!(checked.in_use.len(), 1);
    // The answer rides the status the screen is sent, not only the snapshot.
    let rest = crate::model::RestSections::capture(&runtime.snapshot, None, 1);
    let sent = serde_json::to_value(&rest.status).unwrap();
    assert_eq!(sent["agent_profile_answer"]["request_id"], "check-1");
    assert_eq!(
        sent["agent_profile_answer"]["in_use"][0]["title"],
        "fix-bell"
    );
    assert_eq!(checked.in_use[0].title, "fix-bell");
    assert!(!checked.in_use[0].asleep);
    // The removal itself is refused the same way, before the node is asked.
    change(
        &mut runtime,
        "remove-1",
        serde_json::json!({"op": "remove", "id": "p-work"}),
    );
    let refused = answer(&runtime);
    assert_eq!(refused.state, AnswerState::Refused);
    assert_eq!(refused.code.as_deref(), Some(profiles::IN_USE));
    // With no agent on it, the check names the projects that go back to the
    // agent's default (B27).
    runtime.snapshot.navigator.agents.clear();
    change(
        &mut runtime,
        "check-2",
        serde_json::json!({"op": "remove_check", "id": "p-work"}),
    );
    let checked = answer(&runtime);
    assert!(checked.in_use.is_empty());
    assert_eq!(checked.projects, ["blog"]);
    assert!(!checked.hide_ai, "Hide AI names no profile yet");
    // Hide AI's fallback list naming it is named too, and the delete leaves
    // it there as a missing profile (PRD agent-profiles-phase2 B22).
    let mut settings = hide_ai::AiSettings::default();
    settings
        .add_fallback(
            hide_ai::Item::of(
                hide_ai::ProviderId::CLAUDE,
                Some(ProfileId("p-work".into())),
            ),
            None,
        )
        .unwrap();
    runtime.ingest_ai_settings(settings, None);
    change(
        &mut runtime,
        "check-3",
        serde_json::json!({"op": "remove_check", "id": "p-work"}),
    );
    assert!(answer(&runtime).hide_ai);
    // A sleeping agent counts as one that runs with it (D-11).
    let mut sleeping = project_agents(
        serde_json::from_value(serde_json::json!({"agents": [
            {"pane_id": "w1:p2", "agent": "claude", "agent_status": "idle", "state_change_seq": 1}
        ]}))
        .unwrap(),
    )
    .agents
    .remove(0);
    sleeping.session_id = Some("s-1".into());
    let mut asleep = crate::agent_sleep::SleepRecord::ending(&sleeping, None, 0).unwrap();
    asleep.profile = Some(LaunchProfile {
        id: ProfileId("p-work".into()),
        name: "work".into(),
        account: AccountKey::Folder("/home/me/accounts/work".into()),
    });
    running(&mut runtime, "w1:p2", "p-other", "usage-store");
    runtime.snapshot.ui_state.pane_launches.remove("w1:p2");
    runtime
        .snapshot
        .ui_state
        .agent_sleep
        .records
        .insert("w1:p2".into(), asleep);
    change(
        &mut runtime,
        "check-3",
        serde_json::json!({"op": "remove_check", "id": "p-work"}),
    );
    let checked = answer(&runtime);
    assert_eq!(checked.in_use.len(), 1);
    assert!(checked.in_use[0].asleep);
}

/// A delete check names how many of Settings › Mission's candidates name
/// the profile, beside its projects (PRD agent-profiles-phase2 B22, D-16):
/// the rows of that profile, whatever their model, and no row of the
/// built-in default or of another profile; a profile no row names says
/// nothing of candidates.
#[test]
fn a_delete_check_counts_the_mission_candidates_that_name_the_profile() {
    let mut runtime = listed();
    let row =
        |agent: &str, profile: Option<&str>, model: Option<&str>| crate::missions::Candidate {
            agent: agent.into(),
            profile: profile.map(|id| ProfileId(id.into())),
            model: model.map(str::to_owned),
            effort: None,
            purpose: String::new(),
        };
    runtime.snapshot.ui_state.conductor_settings.candidates = vec![
        row("claude", Some("p-work"), None),
        row("claude", Some("p-work"), Some("opus")),
        row("claude", None, None),
        row("codex", Some("p-team"), None),
    ];
    change(
        &mut runtime,
        "check-1",
        serde_json::json!({"op": "remove_check", "id": "p-work"}),
    );
    assert_eq!(answer(&runtime).candidates, 2);
    assert_eq!(
        serde_json::to_value(answer(&runtime)).unwrap()["candidates"],
        2
    );
    change(
        &mut runtime,
        "check-2",
        serde_json::json!({"op": "remove_check", "id": "p-side"}),
    );
    assert_eq!(answer(&runtime).candidates, 0);
    assert!(
        serde_json::to_value(answer(&runtime))
            .unwrap()
            .get("candidates")
            .is_none()
    );
}

/// A connected device `device` listing `profiles`.
fn device_lists(runtime: &mut Runtime, device: &str, profiles: Vec<ProfileSnapshot>) {
    runtime.snapshot.status.remote.push(RemoteStatusSnapshot {
        target_id: device.into(),
        state: "connected".into(),
        message: None,
        files: RemoteFileListSnapshot::idle(),
        catalog: Default::default(),
        session: None,
        unreachable_since_unix_ms: None,
    });
    let mut kit = runtime.kit_state(device);
    kit.profiles = Some(ProfilesSnapshot {
        state: ProfilesState::Listed,
        version: 1,
        profiles,
        defaults: Default::default(),
        who: Default::default(),
    });
    runtime.kit_states.insert(device.to_owned(), kit);
}

/// Settings › Mission keeps a candidate by its profile's id on the core's
/// machine, as it always has; the agent list a machine is asked for names
/// that candidate by the profile of the same agent and name on that
/// machine, which a plan there takes (with-hide/hide#2589), and says
/// `profile_gone` where that machine lists none. A delete check on a
/// device counts the candidates that name its profile so.
#[test]
fn the_agent_list_names_a_candidate_by_the_asking_machines_profile_of_its_name() {
    let mut runtime = listed();
    let node = runtime.node.to_string();
    device_lists(
        &mut runtime,
        "dev",
        vec![profile("d-work", "claude-code", "work")],
    );
    device_lists(&mut runtime, "bare", Vec::new());
    runtime.snapshot.ui_state.conductor_settings.candidates = vec![crate::missions::Candidate {
        agent: "claude".into(),
        profile: Some(ProfileId("p-work".into())),
        model: None,
        effort: None,
        purpose: "changes".into(),
    }];
    let candidate = |runtime: &mut Runtime, machine: &str| {
        runtime.agent_catalog(machine, None, true).unwrap()["candidates"][0].clone()
    };
    for machine in [node.as_str(), "dev"] {
        let row = candidate(&mut runtime, machine);
        assert_eq!(row["profile"], "work", "{machine}");
        assert_eq!(row["item"], "Claude · work", "{machine}");
        assert!(row.get("profile_gone").is_none(), "{machine}");
    }
    let gone = candidate(&mut runtime, "bare");
    assert_eq!(gone["profile_gone"], true);
    assert!(gone.get("profile").is_none());

    assert!(
        runtime.dispatch_json(
            &serde_json::to_vec(&serde_json::json!({
                "schema_version": SCHEMA_VERSION,
                "kind": "agent_profile_change",
                "payload": {"device_id": "dev", "request_id": "check-dev", "change": {"op": "remove_check", "id": "d-work"}},
            }))
            .unwrap()
        )
    );
    assert_eq!(answer(&runtime).candidates, 1);
}

#[test]
fn the_command_and_the_screen_refuse_the_same_profiles_by_the_same_codes() {
    let mut runtime = listed();
    let node = runtime.node.to_string();
    let refused = |runtime: &mut Runtime, command: ProfileCommand| {
        let line = runtime
            .prepare_agent_profile_command(&node, command)
            .err()
            .expect("refused");
        crate::coordination::split_refusal(&line).0.to_owned()
    };
    let named = |name: &str| ProfileCommand::Remove {
        machine: None,
        kind: "claude".into(),
        name: name.into(),
    };
    // The built-in profile is neither edited nor removed (B28).
    assert_eq!(refused(&mut runtime, named("default")), profiles::BUILT_IN);
    // A name the machine does not list (B16).
    assert_eq!(refused(&mut runtime, named("missing")), profiles::GONE);
    // An agent Hide keeps no profiles for (D-25).
    let add = |kind: &str, account: Option<&str>| ProfileCommand::Add {
        machine: None,
        kind: kind.into(),
        name: "x".into(),
        account: account.map(str::to_owned),
        program: None,
        env: Vec::new(),
        default: false,
    };
    assert_eq!(
        refused(&mut runtime, add("cursor", None)),
        profiles::INVALID
    );
    // A variable that is not KEY=VALUE.
    let mut bad_env = add("claude", None);
    if let ProfileCommand::Add { env, .. } = &mut bad_env {
        env.push("NOEQUALS".into());
    }
    assert_eq!(refused(&mut runtime, bad_env), profiles::INVALID);
    // In use, by the command as on the screen.
    running(&mut runtime, "w1:p1", "p-work", "fix-bell");
    assert_eq!(refused(&mut runtime, named("work")), profiles::IN_USE);
    change(
        &mut runtime,
        "remove",
        serde_json::json!({"op": "remove", "id": "p-work"}),
    );
    assert_eq!(answer(&runtime).code.as_deref(), Some(profiles::IN_USE));
    change(
        &mut runtime,
        "builtin",
        serde_json::json!({"op": "remove", "id": "default"}),
    );
    assert_eq!(answer(&runtime).code.as_deref(), Some(profiles::BUILT_IN));
    // A machine that predates profiles keeps none to change (D-04).
    let mut kit = runtime.kit_state(&node);
    kit.profiles = Some(ProfilesSnapshot::unsupported());
    runtime.kit_states.insert(node.clone(), kit);
    assert_eq!(refused(&mut runtime, named("work")), profiles::UNSUPPORTED);
}

/// A start of Claude with `id` on the runtime's own machine, holding its
/// profile as every start path takes it.
fn hold(runtime: &mut Runtime, id: &str) -> Result<crate::launch::Request, crate::launch::Refusal> {
    let node = runtime.node.to_string();
    runtime.hold_profile_start(
        &node,
        crate::launch::Request::new("claude", Some((ProfileId(id.into()), id.into()))),
    )
}

/// The worker submits the resolved profile and completes its attempt. The
/// guard hands it off on success, unknown, and unwind alike.
fn submitted(
    request: &crate::launch::Request,
    pane: &str,
    id: &str,
) -> crate::launch::holds::Finish {
    let finish = crate::launch::holds::Finish::new(request.hold());
    let launch = crate::engine::AgentLaunch {
        pane_id: pane.into(),
        name: format!("{pane}-agent"),
        launch: crate::launch::Launch::answered(
            "claude",
            id,
            hide_node_link::profiles::ProfileStart {
                name: id.into(),
                account: AccountKey::Folder(format!(
                    "/home/me/accounts/{}",
                    id.trim_start_matches("p-")
                )),
                version: 1,
                env: Vec::new(),
                program: None,
                exec: "/opt/hide".into(),
            },
        ),
        args: Vec::new(),
        codex_daemon: Default::default(),
        wakes: false,
        program: None,
        prompt: None,
    };
    finish.submitted(&launch);
    finish
}

/// What the removal's check finds on `p-work`: (starting, running) agents.
fn in_use(runtime: &mut Runtime) -> (usize, usize) {
    change(
        runtime,
        "check",
        serde_json::json!({"op": "remove_check", "id": "p-work"}),
    );
    let checked = answer(runtime);
    assert_eq!(checked.state, AnswerState::Done, "{checked:?}");
    let starting = checked.in_use.iter().filter(|agent| agent.starting).count();
    (starting, checked.in_use.len() - starting)
}

/// A finished removal job of `p-work` and what the node answered.
fn removal(
    runtime: &Runtime,
    result: Result<(), &'static str>,
) -> (profiles::Prepared, profiles::Outcome) {
    let node = runtime.node.to_string();
    let job = profiles::Prepared {
        machine: node,
        link: runtime.own_node(),
        change: profiles::Change::Remove {
            id: ProfileId("p-work".into()),
            projects: Vec::new(),
        },
        version: 3,
        kind: None,
        request: None,
        runtime: std::sync::Weak::new(),
        notifier: crate::handle::ChangeNotifier::noop(),
        settled: true,
    };
    let outcome = profiles::Outcome {
        list: None,
        result: result
            .map(|()| profiles::Done::default())
            .map_err(profiles::Refusal::code),
    };
    (job, outcome)
}

/// `node`'s list at `version`, with `p-work` as `work` says: listed and
/// being removed or not, or gone.
fn list_at(version: u64, work: Option<bool>) -> crate::runtime::kit::ProfilesRead {
    let profiles = work
        .map(|removing| {
            serde_json::json!([{"id": "p-work", "kind": "claude-code", "name": "work",
                "version": 1, "removing": removing}])
        })
        .unwrap_or_else(|| serde_json::json!([]));
    crate::runtime::kit::ProfilesRead::Listed(
        serde_json::from_value(serde_json::json!({"version": version, "profiles": profiles}))
            .unwrap(),
    )
}

#[test]
fn a_start_and_a_removal_of_one_profile_refuse_each_other_in_either_order() {
    let mut runtime = listed();
    let node = runtime.node.to_string();
    // A start resolving its profile: the removal's check lists it, with no
    // pane to show, and the removal is refused (B27).
    let start = hold(&mut runtime, "p-work").unwrap();
    assert_eq!(in_use(&mut runtime), (1, 0));
    change(
        &mut runtime,
        "remove",
        serde_json::json!({"op": "remove", "id": "p-work"}),
    );
    assert_eq!(answer(&runtime).code.as_deref(), Some(profiles::IN_USE));
    // Another profile is free, and the built-in default holds nothing.
    assert!(hold(&mut runtime, "p-side").is_ok());
    // A start that ended before anything was typed lets the profile go.
    drop(start);
    assert_eq!(in_use(&mut runtime), (0, 0));

    // The other order: a removal whose job is under way refuses a start.
    runtime
        .profile_holds
        .remove(&node, &ProfileId("p-work".into()), 3)
        .unwrap();
    assert_eq!(
        hold(&mut runtime, "p-work").unwrap_err().code,
        crate::launch::PROFILE_GONE
    );
    // A node that did not answer may still make it: still refused.
    let (job, outcome) = removal(&runtime, Err(profiles::UNANSWERED));
    runtime.settle_agent_profiles(&job, &outcome);
    assert!(hold(&mut runtime, "p-work").is_err());
    // A node that refused it leaves the profile to its starts.
    let (job, outcome) = removal(&runtime, Err(profiles::REFUSED));
    runtime.settle_agent_profiles(&job, &outcome);
    assert!(hold(&mut runtime, "p-work").is_ok());
}

#[test]
fn a_completed_start_transfers_to_a_record_before_the_next_removal_check() {
    let mut runtime = listed();
    let start = hold(&mut runtime, "p-work").unwrap();
    let finish = submitted(&start, "w1:p1", "p-work");
    assert_eq!(in_use(&mut runtime), (1, 0));
    drop(finish);
    // No publish or row is needed: removal admission drains completion.
    assert_eq!(in_use(&mut runtime), (0, 1));
    assert_eq!(runtime.profile_holds.unrecorded(), 0);
    assert!(runtime.snapshot.ui_state.pane_launches["w1:p1"].pending);
    // A matching agent takes over the record, then can finish in its pane.
    let record = runtime.snapshot.ui_state.pane_launches["w1:p1"].clone();
    running(&mut runtime, "w1:p1", "p-work", "fix-bell");
    runtime
        .snapshot
        .ui_state
        .pane_launches
        .insert("w1:p1".into(), record);
    let mut rows = runtime.snapshot.navigator.agents.clone();
    let live = ["w1:p1".to_owned()].into();
    runtime.apply_pane_launches(
        &mut rows,
        crate::agent_state::ReadRecordScope::Local(&crate::herdr_import::Held::Nothing),
        Some(&live),
    );
    assert_eq!(in_use(&mut runtime), (0, 1));
    runtime.snapshot.navigator.agents.clear();
    assert_eq!(in_use(&mut runtime), (0, 0));
}

#[test]
fn an_unknown_result_keeps_its_record_until_its_pane_is_seen_gone() {
    let mut runtime = listed();
    let start = hold(&mut runtime, "p-work").unwrap();
    drop(submitted(&start, "w1:p2", "p-work"));
    assert_eq!(in_use(&mut runtime), (0, 1));
    let none = std::collections::HashSet::new();
    runtime.apply_pane_launches(
        &mut [],
        crate::agent_state::ReadRecordScope::Retain,
        Some(&none),
    );
    assert_eq!(in_use(&mut runtime), (0, 1));
    runtime.apply_pane_launches(
        &mut [],
        crate::agent_state::ReadRecordScope::Local(&crate::herdr_import::Held::Nothing),
        Some(&none),
    );
    assert_eq!(in_use(&mut runtime), (0, 0));
}

#[test]
fn a_definite_non_start_releases_even_while_another_clone_survives() {
    let mut runtime = listed();
    let start = hold(&mut runtime, "p-work").unwrap();
    let finish = submitted(&start, "w1:p1", "p-work");
    finish.not_started();
    drop(finish);
    assert_eq!(in_use(&mut runtime), (0, 0));
    assert!(
        !runtime
            .snapshot
            .ui_state
            .pane_launches
            .contains_key("w1:p1")
    );
}

#[test]
fn a_start_unwinding_after_submission_hands_off_its_record_and_a_removed_device_releases_it() {
    let mut runtime = listed();
    let start = hold(&mut runtime, "p-work").unwrap();
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _finish = submitted(&start, "w1:p1", "p-work");
        panic!("worker unwound after submission");
    }));
    assert_eq!(in_use(&mut runtime), (0, 1));
    let holds = runtime.profile_holds.clone();
    let remote = holds
        .hold(
            "device-b",
            &ProfileId("p-work".into()),
            "claude",
            0,
            8,
            &Default::default(),
        )
        .unwrap();
    holds.forget("device-b");
    assert!(
        holds
            .starting("device-b", &ProfileId("p-work".into()))
            .is_empty()
    );
    drop(remote);
    assert_eq!(
        in_use(&mut runtime),
        (0, 1),
        "the other machine's use stays"
    );
}

#[test]
fn a_late_result_cannot_replace_a_newer_start_or_its_bound_session() {
    let mut runtime = listed();
    let first = hold(&mut runtime, "p-work").unwrap();
    let old = submitted(&first, "w1:p1", "p-work");
    let next = hold(&mut runtime, "p-side").unwrap();
    drop(submitted(&next, "w1:p1", "p-side"));
    runtime.finish_profile_starts();
    runtime
        .snapshot
        .ui_state
        .pane_launches
        .get_mut("w1:p1")
        .unwrap()
        .session = Some("new-session".into());
    drop(old);
    runtime.finish_profile_starts();
    let record = &runtime.snapshot.ui_state.pane_launches["w1:p1"];
    assert_eq!(record.profile.as_ref().unwrap().id.0, "p-side");
    assert_eq!(record.session.as_deref(), Some("new-session"));
}

#[test]
fn an_observed_session_before_completion_stays_observed_when_the_result_arrives() {
    let mut runtime = listed();
    let start = hold(&mut runtime, "p-work").unwrap();
    let finish = submitted(&start, "w1:p1", "p-work");
    running(&mut runtime, "w1:p1", "p-work", "working");
    runtime.snapshot.ui_state.pane_launches.clear();
    runtime.snapshot.navigator.agents[0].session_id = Some("observed-session".into());
    drop(finish);
    runtime.finish_profile_starts();
    let record = &runtime.snapshot.ui_state.pane_launches["w1:p1"];
    assert!(!record.pending);
    assert_eq!(record.session.as_deref(), Some("observed-session"));
}

#[test]
fn a_late_profile_result_cannot_replace_the_next_built_in_default_start() {
    let mut runtime = listed();
    let start = hold(&mut runtime, "p-work").unwrap();
    let finish = submitted(&start, "w1:p1", "p-work");
    runtime.record_pane_launch(
        "w1:p1",
        "claude",
        "next-agent",
        &Default::default(),
        None,
        Some("default-session"),
    );
    drop(finish);
    runtime.finish_profile_starts();
    let record = &runtime.snapshot.ui_state.pane_launches["w1:p1"];
    assert!(record.profile.is_none());
    assert_eq!(record.name, "next-agent");
    assert_eq!(record.session.as_deref(), Some("default-session"));
}

#[test]
fn a_finished_wrapper_start_frees_the_profile_it_did_not_run_in() {
    let mut runtime = listed();
    let node = runtime.node.to_string();
    for profile in runtime
        .kit_states
        .get_mut(&node)
        .unwrap()
        .profiles
        .as_mut()
        .unwrap()
        .profiles
        .iter_mut()
    {
        if let Some(folder) = &profile.account {
            profile.account_variables = vec![("CLAUDE_CONFIG_DIR".into(), folder.clone())];
        }
    }
    let start = hold(&mut runtime, "p-work").unwrap();
    drop(submitted(&start, "w1:p1", "p-work"));
    running(&mut runtime, "w1:p1", "p-work", "wrapper");
    runtime
        .ingest_hook_status(
            &node,
            "w1:p1",
            &hide_node_link::panes::HookStatusReport {
                runtime: "claude-code".into(),
                version: hide_agent_hooks::HOOK_VERSION,
                session: Some("wrapper-session".into()),
                turn: None,
                counts: None,
                subagents: None,
                session_start: true,
                waiting: None,
                account: Some(vec![(
                    "CLAUDE_CONFIG_DIR".into(),
                    "/home/me/accounts/side".into(),
                )]),
                refused: None,
                asked: None,
                background: None,
                tells_cover: None,
            },
        )
        .unwrap();
    let mut rows = runtime.snapshot.navigator.agents.clone();
    let live = ["w1:p1".to_owned()].into();
    runtime.apply_pane_launches(
        &mut rows,
        crate::agent_state::ReadRecordScope::Local(&crate::herdr_import::Held::Nothing),
        Some(&live),
    );
    assert_eq!(
        in_use(&mut runtime),
        (0, 0),
        "the wrapper now runs in side, so work is free"
    );
}

#[test]
fn a_removal_whose_answer_was_lost_refuses_starts_until_a_list_newer_than_it_settles_it() {
    let mut runtime = listed();
    let node = runtime.node.to_string();
    let mark = |runtime: &Runtime| {
        runtime
            .profile_holds
            .remove(&node, &ProfileId("p-work".into()), 3)
            .unwrap()
    };
    mark(&runtime);
    let (job, outcome) = removal(&runtime, Err(profiles::UNANSWERED));
    runtime.settle_agent_profiles(&job, &outcome);
    // A list read before the change could apply, at the version it names.
    runtime.ingest_profiles(&node, list_at(3, Some(false)));
    assert!(hold(&mut runtime, "p-work").is_err());
    // The change applied late: being removed.
    runtime.ingest_profiles(&node, list_at(4, Some(true)));
    assert!(hold(&mut runtime, "p-work").is_err());
    // Its removal finished.
    runtime.ingest_profiles(&node, list_at(5, None));
    assert!(hold(&mut runtime, "p-work").is_ok());

    // A list read before the profile existed, answered late, says nothing of
    // a removal planned on a newer one: not listing the profile is settled
    // only by a list newer than the removal.
    mark(&runtime);
    runtime.ingest_profiles(&node, list_at(2, None));
    assert!(hold(&mut runtime, "p-work").is_err());
    runtime.ingest_profiles(&node, list_at(4, None));
    assert!(hold(&mut runtime, "p-work").is_ok());

    // A removal that never applied: a list past its version settles it, as
    // the change can no longer apply on that list.
    mark(&runtime);
    runtime.ingest_profiles(&node, list_at(4, Some(false)));
    assert!(hold(&mut runtime, "p-work").is_ok());
}

#[test]
fn starts_with_a_profile_take_only_launch_records_there_are_and_the_built_in_default_still_starts()
{
    let mut runtime = listed();
    let limit = crate::runtime::agent_choice::PANE_LAUNCH_LIMIT;
    let launch = |name: &str| crate::model::PaneLaunch {
        pending: false,
        start: 0,
        kind: "claude".into(),
        name: name.into(),
        choice: Default::default(),
        session: None,
        profile: None,
    };
    for n in 0..limit - 2 {
        runtime
            .snapshot
            .ui_state
            .pane_launches
            .insert(format!("w9:p{n}"), launch("x"));
    }
    // Two slots left: two starts planned together take them, a third is
    // refused before it runs.
    let first = hold(&mut runtime, "p-work").unwrap();
    let second = hold(&mut runtime, "p-side").unwrap();
    assert_eq!(
        hold(&mut runtime, "p-work").unwrap_err().code,
        crate::launch::LAUNCH_RECORDS_FULL
    );
    // A start on the built-in default is never refused, and takes no slot
    // a start with a profile holds: it is recorded nowhere.
    let node = runtime.node.to_string();
    assert!(
        runtime
            .hold_profile_start(&node, crate::launch::Request::new("claude", None))
            .is_ok()
    );
    runtime.record_pane_launch("w1:d1", "claude", "plain", &Default::default(), None, None);
    assert!(
        !runtime
            .snapshot
            .ui_state
            .pane_launches
            .contains_key("w1:d1")
    );
    // The held starts get their records.
    drop(submitted(&first, "w1:p1", "p-work"));
    drop(submitted(&second, "w1:p2", "p-side"));
    runtime.finish_profile_starts();
    assert!(
        runtime
            .snapshot
            .ui_state
            .pane_launches
            .contains_key("w1:p1")
    );
    assert!(
        runtime
            .snapshot
            .ui_state
            .pane_launches
            .contains_key("w1:p2")
    );
    assert_eq!(runtime.snapshot.ui_state.pane_launches.len(), limit);
}

#[test]
fn a_child_of_the_same_agent_takes_its_parents_account_only_from_a_record_that_describes_the_parent()
 {
    let mut runtime = listed();
    let node = runtime.node.to_string();
    let actor = |pane: &str, kind: &str, name: &str| crate::delivery::Actor {
        pane_id: pane.into(),
        name: name.into(),
        kind: kind.into(),
        device_id: node.clone(),
        session: None,
    };
    let child = |runtime: &Runtime, parent: &crate::delivery::Actor| {
        let profiles = runtime.machine_profiles(&node).cloned();
        let project = runtime.project_agent_profile(&node, ROOT, "claude");
        crate::launch::pick(
            "claude",
            None,
            &runtime.caller_launch_profile(parent, "claude"),
            project.as_ref(),
            profiles.as_ref(),
        )
        .profile()
        .map(|(id, _)| id.0)
    };
    // A parent Hide started on the built-in default is recorded so, and its
    // child starts the same, though the agent's default is `side` (D-32).
    runtime.record_pane_launch("w1:p1", "claude", "boss", &Default::default(), None, None);
    let boss = actor("w1:p1", "claude", "boss");
    assert_eq!(
        runtime.caller_launch_profile(&boss, "claude"),
        crate::launch::Parent::Default
    );
    assert_eq!(child(&runtime, &boss), None);
    // One Hide has no record of (started by hand, or recorded before this
    // rule) is not assumed to run on the default: its child picks as one
    // with no parent does, the project's choice then the agent's default.
    let unknown = actor("w1:p3", "claude", "by-hand");
    assert_eq!(
        runtime.caller_launch_profile(&unknown, "claude"),
        crate::launch::Parent::Unknown
    );
    assert_eq!(child(&runtime, &unknown).as_deref(), Some("p-side"));
    project_default(&mut runtime, "p-work");
    assert_eq!(child(&runtime, &unknown).as_deref(), Some("p-work"));
    // A record that describes another agent of the pane is no answer.
    let other = actor("w1:p1", "claude", "someone-else");
    assert_eq!(
        runtime.caller_launch_profile(&other, "claude"),
        crate::launch::Parent::Unknown
    );
    // Another agent hands down nothing.
    assert_eq!(
        runtime.caller_launch_profile(&actor("w1:p1", "codex", "boss"), "claude"),
        crate::launch::Parent::None
    );
}

#[test]
fn a_project_that_preselects_work_starts_the_default_account_when_the_default_is_named_and_work_when_nothing_is()
 {
    let mut runtime = listed();
    let node = runtime.node.to_string();
    project_default(&mut runtime, "p-work");
    let profiles = runtime.machine_profiles(&node).cloned();
    let project = runtime.project_agent_profile(&node, ROOT, "claude");
    let pick = |chosen: Option<&str>, parent: crate::launch::Parent| {
        let chosen = chosen
            .map(|id| crate::launch::chosen_id("claude", id, profiles.as_ref()))
            .transpose()
            .unwrap();
        crate::launch::pick(
            "claude",
            chosen,
            &parent,
            project.as_ref(),
            profiles.as_ref(),
        )
        .profile()
        .map(|(id, _)| id.0)
    };
    // The start panel's `Claude Code` names the built-in default: the account
    // the project preselected for an unchosen start does not take its place.
    assert_eq!(pick(Some("default"), crate::launch::Parent::None), None);
    // `hide agent spawn` with no `--profile` and no same-kind parent takes the
    // project's preselection.
    assert_eq!(
        pick(None, crate::launch::Parent::None).as_deref(),
        Some("p-work")
    );
    // A same-kind child takes its parent's item, whatever the project chose.
    assert_eq!(pick(None, crate::launch::Parent::Default), None);
    let side = crate::launch::LaunchProfile {
        id: ProfileId("p-side".into()),
        name: "side".into(),
        account: AccountKey::Folder("/home/me/accounts/side".into()),
    };
    assert_eq!(
        pick(None, crate::launch::Parent::Profile(side)).as_deref(),
        Some("p-side")
    );
}

#[test]
fn the_panel_shows_the_choice_it_was_sent_while_a_start_naming_nothing_picks_again_when_it_starts()
{
    let mut runtime = listed();
    let node = runtime.node.to_string();
    let mut project = workspace("project", "blog", ROOT, Vec::new());
    project.device_id = node.clone();
    project.path = ROOT.to_owned();
    runtime.snapshot.navigator.workspaces = vec![project];
    project_default(&mut runtime, "p-work");
    runtime.refresh_start_profile_catalog();
    let shown = |runtime: &Runtime| {
        runtime.snapshot.status.start_profiles["project"].profiles["claude-code"].clone()
    };
    assert_eq!(shown(&runtime), "p-work");
    // The project's choice moves in another window before the panel's start
    // reaches the core, and the panel has not yet read it: a start that names
    // nothing takes the new choice, one that names the shown item the shown one.
    project_default(&mut runtime, "p-side");
    assert_eq!(shown(&runtime), "p-work");
    let start = |chosen: Option<&str>| {
        runtime
            .new_start_profile(&node, Some("claude"), Some(ROOT), chosen)
            .map(|profile| profile.map(|(id, _)| id.0))
    };
    assert_eq!(start(None), Ok(Some("p-side".into())));
    assert_eq!(start(Some("p-work")), Ok(Some("p-work".into())));
}

/// A node that answers each call from a script, in order, and keeps what it
/// was asked.
struct Scripted {
    answers: Mutex<Vec<Result<serde_json::Value, hide_node_link::ErrorCode>>>,
    asked: Mutex<Vec<hide_node_link::protocol::Call>>,
}

impl crate::node_access::NodeLink for Scripted {
    fn call(
        &self,
        call: hide_node_link::protocol::Call,
        _: std::time::Duration,
    ) -> Result<hide_node_link::LinkAnswer, hide_node_link::LinkError> {
        self.asked.lock().unwrap().push(call);
        match self.answers.lock().unwrap().remove(0) {
            Ok(value) => Ok(value.into()),
            Err(code) => Err(hide_node_link::LinkError::Refused(
                hide_node_link::HostError::new(code, "refused"),
            )),
        }
    }
}

#[test]
fn a_removal_made_again_on_a_moved_list_is_refused_for_an_agent_that_started_with_the_profile_meanwhile()
 {
    let shared = SharedRuntime::new(listed());
    let node = shared.lock().unwrap().node.to_string();
    // The removal was planned on version 3 with nothing on the profile.
    let link = Arc::new(Scripted {
        answers: Mutex::new(vec![
            Err(hide_node_link::ErrorCode::Conflict),
            Ok(serde_json::json!({"version": 4, "profiles": [
                {"id": "p-work", "kind": "claude-code", "name": "work", "version": 1}
            ]})),
        ]),
        asked: Mutex::new(Vec::new()),
    });
    let job = {
        let mut runtime = shared.lock().unwrap();
        runtime
            .profile_holds
            .remove(&node, &ProfileId("p-work".into()), 3)
            .unwrap();
        // Meanwhile a list past the removal ended its mark, an agent started
        // with the profile, and its row carries the use: no start holds it.
        runtime.ingest_profiles(&node, list_at(4, Some(false)));
        let start = hold(&mut runtime, "p-work").unwrap();
        running(&mut runtime, "w1:p1", "p-work", "fix-bell");
        drop(start);
        assert!(
            !runtime
                .profile_holds
                .is_removing(&node, &ProfileId("p-work".into()))
        );
        assert!(
            runtime
                .profile_holds
                .starting(&node, &ProfileId("p-work".into()))
                .is_empty()
        );
        profiles::Prepared {
            machine: node.clone(),
            link: Arc::clone(&link) as Arc<dyn crate::node_access::NodeLink>,
            change: profiles::Change::Remove {
                id: ProfileId("p-work".into()),
                projects: Vec::new(),
            },
            version: 3,
            kind: None,
            request: Some("delete".into()),
            runtime: shared.weak(),
            notifier: crate::handle::ChangeNotifier::noop(),
            settled: false,
        }
    };
    // The node refuses the stale version; the removal made again is checked
    // as its plan was, and refused without asking the node again.
    let line = job.run().unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&line).0,
        profiles::IN_USE,
        "{line}"
    );
    let asked = link.asked.lock().unwrap();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(matches!(
        asked[1],
        hide_node_link::protocol::Call::ProfileList { .. }
    ));
    drop(asked);
    // The screen's answer lists the agent the delete would pull the account
    // from; the agent keeps its profile, and the runtime is free for the
    // next change.
    let mut runtime = shared.lock().unwrap();
    let answered = answer(&runtime);
    assert_eq!(answered.code.as_deref(), Some(profiles::IN_USE));
    assert_eq!(
        answered
            .in_use
            .iter()
            .map(|agent| (agent.pane_id.as_str(), agent.starting))
            .collect::<Vec<_>>(),
        [("w1:p1", false)]
    );
    assert!(hold(&mut runtime, "p-work").is_ok());
}

/// D-30, D-32, B14: a project's default whose removal its machine is
/// making (an answer that was lost leaves the project naming it) is passed
/// over by a new start, as the start panel preselects it from the same
/// judgment the snapshot carries, while a start that chose it is refused.
#[test]
fn a_project_default_being_removed_is_passed_over_by_the_start_and_the_screen_alike() {
    let mut runtime = listed();
    let node = runtime.node.to_string();
    let listed_profile =
        |id: &str, name: &str, removing: bool| hide_node_link::profiles::ListedProfile {
            id: ProfileId(id.into()),
            kind: "claude-code".into(),
            name: name.into(),
            account: Some(hide_agent_adapter::AccountRef::Folder(format!(
                "/home/me/accounts/{name}"
            ))),
            program: None,
            env_keys: Vec::new(),
            empty_env_keys: Vec::new(),
            env: None,
            version: 1,
            removing,
            place: None,
            login: None,
            account_variables: Vec::new(),
            account_key: Some(AccountKey::Folder(format!("/home/me/accounts/{name}"))),
            program_words: false,
            shares: false,
        };
    let list = hide_node_link::profiles::ProfileList {
        version: 4,
        profiles: vec![
            listed_profile("p-work", "work", true),
            listed_profile("p-side", "side", false),
        ],
        defaults: [("claude-code".to_owned(), ProfileId("p-side".into()))].into(),
        who: Default::default(),
        unjudged: None,
    };
    runtime.ingest_profiles(&node, crate::runtime::kit::ProfilesRead::Listed(list));
    project_default(&mut runtime, "p-work");
    let mut project = workspace("project", "blog", ROOT, Vec::new());
    project.device_id = node.clone();
    project.path = ROOT.to_owned();
    runtime.snapshot.navigator.workspaces = vec![project];
    runtime.refresh_start_profile_catalog();
    assert_eq!(
        runtime.snapshot.status.start_profiles["project"].profiles["claude-code"],
        "p-side"
    );
    let start = runtime
        .new_start_profile(&node, Some("claude"), Some(ROOT), None)
        .map(|profile| profile.map(|(id, _)| id.0));
    assert_eq!(start, Ok(Some("p-side".into())));
    let shown = serde_json::to_value(runtime.machine_profiles(&node).unwrap()).unwrap();
    let startable = |id: &str| {
        shown["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|profile| profile["id"] == id)
            .map(|profile| profile["startable"].clone())
    };
    assert_eq!(startable("p-work"), Some(serde_json::json!(false)));
    assert_eq!(startable("p-side"), Some(serde_json::json!(true)));
    assert!(
        runtime
            .new_start_profile(&node, Some("claude"), Some(ROOT), Some("p-work"))
            .is_err(),
        "a start that chose it is refused"
    );
}

/// A change of project, machine, agent or profile state must reach the
/// preselection before the next start panel reads it.
#[test]
fn automatic_start_choices_follow_their_inputs_and_forget_old_projects() {
    let mut runtime = listed();
    let node = runtime.node.to_string();
    let mut project = workspace("project", "blog", ROOT, Vec::new());
    project.device_id = node.clone();
    project.path = ROOT.to_owned();
    runtime.snapshot.navigator.workspaces = vec![project];
    runtime.refresh_start_profile_catalog();
    let picked = |runtime: &Runtime, kind: &str| {
        runtime.snapshot.status.start_profiles["project"].profiles[kind].clone()
    };
    assert_eq!(picked(&runtime, "claude-code"), "p-side");
    assert_eq!(picked(&runtime, "codex"), "default");
    project_default(&mut runtime, "default");
    // Exercise the same settings-change hook as a persisted project edit.
    let record = runtime
        .snapshot
        .ui_state
        .project_settings
        .values()
        .next()
        .unwrap()
        .clone();
    runtime.project_settings_changed(None, &record);
    assert_eq!(picked(&runtime, "claude-code"), "default");
    project_default(&mut runtime, "p-work");
    let record = runtime
        .snapshot
        .ui_state
        .project_settings
        .values()
        .next()
        .unwrap()
        .clone();
    runtime.project_settings_changed(None, &record);
    assert_eq!(picked(&runtime, "claude-code"), "p-work");
    let mut kit = runtime.kit_state(&node);
    kit.profiles.as_mut().unwrap().profiles[0].install =
        Some(crate::model::ProfileInstall::RemoveFailed);
    kit.profiles.as_mut().unwrap().profiles[0].startable = false;
    runtime.set_kit_state(&node, kit);
    assert_eq!(picked(&runtime, "claude-code"), "p-side");
    runtime.snapshot.navigator.workspaces[0].device_id = "other".to_owned();
    runtime.refresh_start_profile_catalog();
    assert_eq!(picked(&runtime, "claude-code"), "default");
    runtime.snapshot.navigator.workspaces.clear();
    runtime.refresh_start_profile_catalog();
    assert!(runtime.snapshot.status.start_profiles.is_empty());
}

/// The share of the weekly window `used` of an account, open for three
/// more days.
fn weekly_reading(
    used_percent: f64,
) -> crate::usage::model::Cell<crate::usage::model::LimitReading> {
    use crate::usage::model::*;
    Cell::Reading {
        value: LimitReading {
            windows: vec![WindowReading {
                kind: WindowKind::Weekly,
                scope: Scope::All,
                outcome: WindowOutcome::Open {
                    used_percent,
                    resets_at_s: unix_milliseconds() / 1000 + 3 * 24 * 3_600,
                },
            }],
        },
        freshness: Freshness::Fresh,
        observed_at_ms: 0,
    }
}

/// What is used of the week of Claude's default account, `work` and `side`.
fn weeks_used(runtime: &mut Runtime, default: f64, work: f64, side: f64) {
    use crate::usage::model::{AgentUsage, Cell, ProfileUsage};
    let profile = |id: &str, used: f64| ProfileUsage {
        id: id.to_owned(),
        shared: false,
        limits: Some(weekly_reading(used)),
    };
    runtime.ingest_usage(vec![AgentUsage {
        agent: "claude".to_owned(),
        limits: weekly_reading(default),
        consumption: Cell::Unsupported,
        profiles: vec![profile("p-work", work), profile("p-side", side)],
    }]);
}

fn goes_on_by_itself(runtime: &mut Runtime) {
    let on = serde_json::json!({"op": "enable", "agent": "claude-code", "enabled": true});
    assert!(runtime.set_auto_switch(serde_json::from_value(on).unwrap()));
}

/// Operator decision 2026-12-30: a start nobody named an account for begins
/// in the operator's default, and in the next account while that one is all
/// but used up and the agent may go on by itself. A named one stays.
#[test]
fn a_start_begins_in_the_next_account_while_its_own_is_all_but_used_up() {
    let mut runtime = listed();
    let node = runtime.node.to_string();
    let start = |runtime: &Runtime, chosen: Option<&str>| {
        runtime
            .new_start_profile(&node, Some("claude"), Some(ROOT), chosen)
            .unwrap()
            .map_or_else(|| "default".to_owned(), |(id, _)| id.0)
    };
    weeks_used(&mut runtime, 0.0, 0.0, 95.0);
    assert_eq!(start(&runtime, None), "p-side", "the switch is off");
    goes_on_by_itself(&mut runtime);
    // `side` is last in the list, so the next one is at its top.
    assert_eq!(start(&runtime, None), "default");
    assert_eq!(start(&runtime, Some("p-side")), "p-side", "it was named");
    weeks_used(&mut runtime, 90.0, 0.0, 95.0);
    assert_eq!(start(&runtime, None), "p-work");
    weeks_used(&mut runtime, 0.0, 0.0, 89.0);
    assert_eq!(start(&runtime, None), "p-side", "there is room left");
    weeks_used(&mut runtime, 90.0, 95.0, 100.0);
    assert_eq!(start(&runtime, None), "p-side", "no account has room");

    // Another sign-in of the same account has the same limit, whatever was
    // read of it.
    weeks_used(&mut runtime, 0.0, 0.0, 95.0);
    let who = |same_as: Option<&str>| hide_node_link::profiles::AccountWho {
        name: "me@example.invalid".to_owned(),
        same_as: same_as.map(str::to_owned),
    };
    let listed = runtime.kit_states.get_mut(&node).unwrap();
    listed.profiles.as_mut().unwrap().who = [(
        "claude-code".to_owned(),
        [
            ("default".to_owned(), who(None)),
            ("p-side".to_owned(), who(Some("default"))),
        ]
        .into(),
    )]
    .into();
    assert_eq!(start(&runtime, None), "p-work");
}

/// A child begins where its parent runs, and gives way the same.
#[test]
fn a_child_begins_in_the_next_account_while_its_parents_is_all_but_used_up() {
    let mut runtime = listed();
    let node = runtime.node.to_string();
    runtime.record_pane_launch(
        "w1:p1",
        "claude",
        "boss",
        &Default::default(),
        Some(&LaunchProfile {
            id: ProfileId("p-work".to_owned()),
            name: "work".to_owned(),
            account: AccountKey::Folder("/home/me/accounts/work".to_owned()),
        }),
        None,
    );
    let boss = crate::delivery::Actor {
        pane_id: "w1:p1".into(),
        name: "boss".into(),
        kind: "claude".into(),
        device_id: node,
        session: None,
    };
    let child = |runtime: &Runtime, named: Option<&str>| {
        runtime
            .spawn_request(&boss, None, "claude", named, ROOT)
            .unwrap()
            .target
            .profile
            .0
    };
    goes_on_by_itself(&mut runtime);
    weeks_used(&mut runtime, 0.0, 50.0, 0.0);
    assert_eq!(child(&runtime, None), "p-work");
    weeks_used(&mut runtime, 0.0, 95.0, 0.0);
    assert_eq!(child(&runtime, None), "p-side");
    assert_eq!(child(&runtime, Some("work")), "p-work", "it was named");
}

/// A row says the account its agent runs in only when that is not the
/// operator's default, the original one by whose sign-in it is; `hide agent
/// list` goes on naming the profile `--profile` takes.
#[test]
fn a_row_names_its_account_beside_the_operators_default() {
    let mut runtime = listed();
    let node = runtime.node.to_string();
    running(&mut runtime, "w1:p1", "p-work", "Fix the parser");
    running(&mut runtime, "w1:p2", "p-side", "Fix the printer");
    running(&mut runtime, "w1:p3", "p-side", "Fix the reader");
    runtime
        .snapshot
        .ui_state
        .pane_launches
        .get_mut("w1:p3")
        .unwrap()
        .profile = None;
    let shown = |runtime: &Runtime| {
        let mut rows = runtime.snapshot.navigator.agents.clone();
        runtime.lay_profiles(&mut rows);
        rows.into_iter().map(|row| row.profile).collect::<Vec<_>>()
    };
    let named = |name: &str| Some(name.to_owned());
    // Its machine cannot say whose the original account is.
    assert_eq!(shown(&runtime), [named("p-work"), None, named("default")]);
    let listed = runtime.kit_states.get_mut(&node).unwrap();
    let listed = listed.profiles.as_mut().unwrap();
    let who = hide_node_link::profiles::AccountWho {
        name: "me@example.invalid".to_owned(),
        same_as: None,
    };
    listed.who = [(
        "claude-code".to_owned(),
        [("default".to_owned(), who)].into(),
    )]
    .into();
    assert_eq!(
        shown(&runtime),
        [named("p-work"), None, named("me@example.invalid")]
    );
    let listed = runtime.kit_states.get_mut(&node).unwrap();
    listed.profiles.as_mut().unwrap().defaults.clear();
    assert_eq!(shown(&runtime), [named("p-work"), named("p-side"), None]);
}

/// PRD agent-profiles-phase2 B11, D-09, B9, D-11: `hide agent catalog`
/// lists every agent item a start can take, its built-in default then each
/// startable profile by its `--profile` name, with the models its own
/// environment listed (the agent's default list, marked, when its read
/// failed), and its own account's weekly figure; a profile the read has not
/// reached yet is unread, and the model read asks for every such profile.
#[test]
fn the_catalog_lists_each_profile_as_an_item_with_its_own_models_and_its_accounts_usage() {
    use crate::model::BackgroundAiProfileModels;
    use crate::usage::model::{AgentUsage, Cell, ProfileUsage};
    use hide_node_link::profiles::ProfileLogin;
    use serde_json::json;
    use std::collections::BTreeMap;

    let mut runtime = listed();
    let node = runtime.node.to_string();
    {
        let profiles = runtime
            .kit_states
            .get_mut(&node)
            .unwrap()
            .profiles
            .as_mut()
            .unwrap();
        profiles.profiles[0].login = Some(ProfileLogin::SignedIn);
        profiles.profiles[1].login = Some(ProfileLogin::SignedOut);
        // A gateway: the default account through a wrapper of its own.
        let mut gateway = profile("p-gw", "claude-code", "gw");
        gateway.account = None;
        gateway.program = Some("/home/me/bin/claude-gw".to_owned());
        gateway.account_key = Some(AccountKey::Default);
        // Another profile in `work`'s account, and one being removed.
        let mut twin = profile("p-twin", "claude-code", "twin");
        twin.account_key = profiles.profiles[0].account_key.clone();
        let mut leaving = profile("p-old", "claude-code", "old");
        leaving.startable = false;
        profiles.profiles.splice(2..2, [gateway, twin, leaving]);
    }
    let asked: Vec<(&str, String)> = runtime
        .ai_request()
        .items
        .iter()
        .map(|item| (item.provider.as_str(), item.profile.0.clone()))
        .collect();
    assert_eq!(
        asked,
        [
            ("claude", "p-work".to_owned()),
            ("claude", "p-side".to_owned()),
            ("claude", "p-gw".to_owned()),
            ("claude", "p-twin".to_owned()),
            ("codex", "p-team".to_owned()),
        ],
        "every startable profile's list is read, in the list's order"
    );

    runtime.ingest_ai_settings(hide_ai::AiSettings::default(), None);
    let mut read = super::agents_settings_remote::ready_read(&["claude", "codex"]);
    let claude = read
        .providers
        .iter_mut()
        .find(|row| row.id == "claude")
        .unwrap();
    claude.model_labels = BTreeMap::from([("m-1".to_owned(), "Model One".to_owned())]);
    claude.cli_default_model = Some("m-2".to_owned());
    let takes = |efforts: &[&str]| crate::model::BackgroundAiModelEfforts {
        default: None,
        takes: Some(efforts.iter().map(|&effort| effort.to_owned()).collect()),
    };
    claude.model_efforts = BTreeMap::from([("m-1".to_owned(), takes(&["low", "max"]))]);
    claude.profile_models = vec![
        BackgroundAiProfileModels {
            profile: "p-work".to_owned(),
            version: 1,
            models: vec!["opus".to_owned()],
            model_labels: BTreeMap::from([("opus".to_owned(), "glm-4.6".to_owned())]),
            cli_default_model: Some("opus".to_owned()),
            model_efforts: BTreeMap::from([("opus".to_owned(), takes(&["high"]))]),
            ..BackgroundAiProfileModels::default()
        },
        BackgroundAiProfileModels {
            profile: "p-side".to_owned(),
            version: 1,
            models_unavailable_reason: Some("models_not_read".to_owned()),
            ..BackgroundAiProfileModels::default()
        },
    ];
    runtime.ingest_background_ai(read);
    runtime.ingest_usage(vec![AgentUsage {
        agent: "claude".to_owned(),
        limits: weekly_reading(30.0),
        consumption: Cell::Unsupported,
        profiles: vec![
            ProfileUsage {
                id: "p-work".to_owned(),
                shared: false,
                limits: Some(weekly_reading(95.0)),
            },
            ProfileUsage {
                id: "p-twin".to_owned(),
                shared: true,
                limits: None,
            },
        ],
    }]);

    let catalog = runtime.agent_catalog(&node, None, false).unwrap();
    let items = catalog["items"].as_array().unwrap();
    let rows_of = |id: &str| -> Vec<&str> {
        items
            .iter()
            .filter(|item| item["id"] == id)
            .map(|item| item["profile"].as_str().unwrap())
            .collect()
    };
    assert_eq!(
        rows_of("claude-code"),
        ["default", "work", "side", "gw", "twin"]
    );
    assert_eq!(rows_of("codex"), ["default", "team"]);
    let row = |id: &str, profile: &str| {
        items
            .iter()
            .find(|item| item["id"] == id && item["profile"] == profile)
            .cloned()
            .unwrap_or_else(|| panic!("no {id} {profile} in {catalog}"))
    };

    let default = row("claude-code", "default");
    assert_eq!(default["models"], json!(["m-1", "m-2"]));
    assert_eq!(default["model_labels"], json!({"m-1": "Model One"}));
    assert_eq!(default["models_from_default"], false);
    assert_eq!(default["cli_default_model"], "m-2");
    assert_eq!(
        default["model_efforts"],
        json!({"m-1": {"takes": ["low", "max"]}}),
        "a model the CLI says nothing of is absent"
    );

    let work = row("claude-code", "work");
    assert_eq!(work["models"], json!(["opus"]), "a start passes the value");
    assert_eq!(work["model_labels"], json!({"opus": "glm-4.6"}));
    assert_eq!(work["models_from_default"], false);
    assert_eq!(work["cli_default_model"], "opus", "its own account's");
    assert_eq!(work["model_efforts"], json!({"opus": {"takes": ["high"]}}));
    assert_eq!(work["signed_in"], true);
    assert_eq!(work["weekly_used_percent"], 95.0);
    assert!(work["weekly_resets_at_ms"].is_u64());
    assert_eq!(work["past_usage_limit"], true, "past the 90% limit");

    let side = row("claude-code", "side");
    assert_eq!(
        side["models"],
        json!(["m-1", "m-2"]),
        "a list that could not be read is the agent's"
    );
    assert_eq!(side["models_from_default"], true);
    assert_eq!(side["model_efforts"], json!({}), "another account's list");
    assert!(
        side["cli_default_model"].is_null(),
        "what an unread account runs is unknown"
    );
    assert!(side["models_unavailable_reason"].is_null());
    assert_eq!(side["signed_in"], false);
    assert!(
        side["weekly_used_percent"].is_null(),
        "its account has no reading"
    );

    let twin = row("claude-code", "twin");
    assert_eq!(
        twin["weekly_used_percent"], 95.0,
        "a profile in another's account reads that account's figure"
    );

    let gateway = row("claude-code", "gw");
    assert!(gateway["models"].is_null());
    assert_eq!(gateway["models_unavailable_reason"], "models_unread");
    assert!(
        gateway["weekly_used_percent"].is_null(),
        "a wrapper may run the default account elsewhere"
    );
    assert_eq!(gateway["past_usage_limit"], false);
    assert_eq!(
        row("codex", "team")["models_unavailable_reason"],
        "models_unread"
    );
    assert_eq!(catalog["models_read_pending"], true);

    // A read nobody observes asks no list, only whether the agents are
    // signed in: the names stay the ones last read, for every reader of
    // the snapshot's rows (a phone's mission card reads them there).
    let mut unobserved = super::agents_settings_remote::ready_read(&["claude", "codex"]);
    for row in &mut unobserved.providers {
        row.models.clear();
        row.models_unavailable_reason = Some(crate::ai::NOT_OBSERVED.to_owned());
    }
    runtime.ingest_background_ai(unobserved);
    let default_profile = hide_agent_adapter::ProfileId::default_profile();
    let work_profile = hide_agent_adapter::ProfileId("p-work".to_owned());
    assert_eq!(
        (
            runtime.model_label(&node, "claude", &default_profile, "m-1"),
            runtime.model_label(&node, "claude", &work_profile, "opus"),
        ),
        (Some("Model One".to_owned()), Some("glm-4.6".to_owned())),
        "named as before the read nobody observed"
    );
    let rows = serde_json::to_value(&runtime.snapshot.status.background_ai.providers).unwrap();
    let claude_row = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["agent"] == "claude-code")
        .unwrap();
    assert_eq!(claude_row["model_labels"], json!({"m-1": "Model One"}));
    assert_eq!(
        claude_row["profile_models"][0]["model_labels"],
        json!({"opus": "glm-4.6"})
    );

    // `work` is edited: the list read before the edit is not its list, and
    // a read is asked for again.
    runtime
        .kit_states
        .get_mut(&node)
        .unwrap()
        .profiles
        .as_mut()
        .unwrap()
        .profiles[0]
        .version = 2;
    let edited = runtime.agent_catalog(&node, None, false).unwrap();
    let edited_work = edited["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["profile"] == "work")
        .unwrap();
    assert!(edited_work["models"].is_null(), "{edited_work}");
    assert_eq!(edited_work["models_unavailable_reason"], "models_unread");
    assert_eq!(edited["models_read_pending"], true);

    let late = runtime.agent_catalog(&node, None, true).unwrap();
    assert_eq!(late["models_read_pending"], false);
    let late_gateway = late["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["profile"] == "gw")
        .unwrap();
    assert_eq!(
        late_gateway["models_unavailable_reason"],
        "models_read_timeout"
    );
    assert!(late_gateway["cli_default_model"].is_null());
}

/// A copy the operator's definition folder gives a folder of its own is an
/// agent of its own (mission-187): it starts under its own id in its own
/// account whatever the copied agent's defaults, switch and hook are, a
/// session found in that account comes back as it, and the copied agent's own
/// starts and items name nothing of it. Its file changed puts a kit pass in
/// line, and its file gone leaves nothing that starts it.
#[test]
fn a_copy_with_a_folder_of_its_own_starts_as_itself_beside_the_agent_it_copies() {
    use crate::runtime::start_hook::{HookRefusal, StartHook};
    use hide_agent_adapter::definition::{Catalog, UserFile};
    let _tables = crate::test_tables::own();
    let mut runtime = listed();
    let node = runtime.node.to_string();
    let read = |files: &[(&str, &str)]| {
        let files = files.iter().map(|(id, rest)| UserFile::Text {
            name: format!("{id}.toml"),
            text: format!(
                "schema = 1\nid = \"{id}\"\nname = \"Mine\"\nbased_on = \"claude-code\"\nexecutables = [\"{id}\"]\n{rest}"
            ),
        });
        Catalog::read(files.collect())
    };
    let settle = |runtime: &mut Runtime, catalog: Catalog| {
        hide_agent_adapter::replace_copies(&catalog.definitions);
        runtime.settle_agent_definitions(PathBuf::from("/home/me"), Ok(catalog));
    };
    settle(&mut runtime, read(&[]));
    runtime.local_kit_pending = None;
    settle(&mut runtime, read(&[("mine", "home = \"~/.mine\"\n")]));
    assert!(
        runtime.local_kit_pending.take().is_some(),
        "a pass is queued"
    );
    settle(&mut runtime, read(&[("mine", "home = \"~/.mine\"\n")]));
    assert!(runtime.local_kit_pending.is_none(), "nothing moved");

    // The node's list, as `hide_host::profiles` makes it from the file.
    let account = AccountKey::Folder("/home/me/.mine".to_owned());
    let mine = serde_json::json!({
        "id": "file-mine", "kind": "claude-code", "name": "Mine", "version": 9,
        "account": {"folder": "/home/me/.mine"}, "program": "mine",
        "account_key": {"folder": "/home/me/.mine"},
    });
    let list = |runtime: &mut Runtime, profiles: serde_json::Value| {
        let list = serde_json::json!({"version": 4, "profiles": profiles,
            "defaults": {"claude-code": "p-side"}});
        runtime.ingest_profiles(
            &node,
            crate::runtime::kit::ProfilesRead::Listed(serde_json::from_value(list).unwrap()),
        );
    };
    let side = serde_json::json!({"id": "p-side", "kind": "claude-code", "name": "side",
        "version": 1, "account_key": {"folder": "/home/me/accounts/side"}});
    list(&mut runtime, serde_json::json!([side, mine]));
    let own = Some((ProfileId::of_copy("mine"), "Mine".to_owned()));

    // Whatever a start names, the copy has its one way to run.
    for chosen in [None, Some("default"), Some("file-mine")] {
        assert_eq!(
            runtime.new_start_profile(&node, Some("mine"), Some(ROOT), chosen),
            Ok(own.clone()),
            "{chosen:?}"
        );
    }
    let request = crate::launch::Request::new("mine", None);
    assert_eq!((request.kind(), request.shown().as_str()), ("mine", "Mine"));
    assert_eq!(request.profile(), own);
    // A session Hide lists as the copied agent's comes back as the copy it
    // ran in, and one in the copied agent's account as that agent.
    let from = runtime.session_profile(&node, "claude", &account).unwrap();
    let back = crate::launch::Request::new("claude", from);
    assert_eq!((back.kind(), back.profile()), ("mine", own));
    assert_eq!(
        runtime.new_start_profile(&node, Some("claude"), None, None),
        Ok(Some((ProfileId("p-side".to_owned()), "side".to_owned())))
    );
    assert!(crate::agent_sleep::sleeps_kind("mine"));
    assert!(crate::fork::forkable("mine").is_some());

    // The copied agent off, which a kit report says, stops its own starts and
    // not the copy's, whose own hook decides.
    let piece = |state| hide_kit::PieceReport {
        state,
        reason: None,
        why: None,
        location: None,
        settings: None,
    };
    runtime.ingest_kit_report(
        &node,
        &hide_kit::KitReport {
            agents: vec![hide_kit::AgentReport {
                id: "claude-code".to_owned(),
                label: "Claude Code".to_owned(),
                availability: hide_kit::Availability::NotInstalled,
                enabled: false,
                chosen: true,
                skill: piece(hide_kit::ComponentState::Off),
                hook: None,
                update: None,
                doc_url: String::new(),
            }],
            profiles: vec![hide_kit::ProfileReport {
                id: ProfileId::of_copy("mine"),
                version: 9,
                place: hide_kit::ProfilePlace::Own {
                    folder: "/home/me/.mine".to_owned(),
                    hook: Some(piece(hide_kit::ComponentState::Installed)),
                    skill: None,
                },
            }],
            ..Default::default()
        },
    );
    assert_eq!(
        runtime.start_hook(&node, "claude", None),
        StartHook::Refused(HookRefusal::Off)
    );
    let hook = |runtime: &Runtime| runtime.start_hook(&node, "mine", Some("file-mine"));
    assert_eq!(hook(&runtime), StartHook::Ready);

    let catalog = runtime.agent_catalog(&node, None, true).unwrap();
    let items: Vec<(&str, &str, bool)> = catalog["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["spawn"] == true)
        .filter(|item| ["claude", "mine"].contains(&item["agent"].as_str().unwrap()))
        .map(|item| {
            (
                item["agent"].as_str().unwrap(),
                item["profile"].as_str().unwrap(),
                item["installed"] == true,
            )
        })
        .collect();
    assert_eq!(
        items,
        [
            ("claude", "default", false),
            ("claude", "side", false),
            ("mine", "default", true)
        ]
    );

    list(&mut runtime, serde_json::json!([side]));
    assert_eq!(
        hook(&runtime),
        StartHook::Pass(HookRefusal::Unchecked),
        "a machine that does not have it yet is asked"
    );
    settle(&mut runtime, read(&[]));
    assert!(runtime.local_kit_pending.take().is_some(), "its hook goes");
    assert!(!crate::agent_sleep::sleeps_kind("mine"));
    assert_eq!(hide_agent_adapter::start_kind("mine"), None);
}

/// A node whose sign-in names its page, then waits until it is let go of or
/// `finish` is raised, and answers with an account in `FOLDER`, or that
/// nobody signed in while it `refuses`. It takes the code its page gave once
/// `reads_codes`.
#[derive(Default)]
struct SignsIn {
    finish: std::sync::atomic::AtomicBool,
    reads_codes: std::sync::atomic::AtomicBool,
    refuses: std::sync::atomic::AtomicBool,
    asked: Mutex<Vec<hide_node_link::protocol::Call>>,
}

const FOLDER: &str = "/home/me/.hide/accounts/claude-code/1";
const PAGE: &str = "https://sign.in/here";

impl crate::node_access::NodeLink for SignsIn {
    fn call(
        &self,
        call: hide_node_link::protocol::Call,
        _: std::time::Duration,
    ) -> Result<hide_node_link::LinkAnswer, hide_node_link::LinkError> {
        let code = matches!(
            call,
            hide_node_link::protocol::Call::AccountSignInCode { .. }
        );
        self.asked.lock().unwrap().push(call);
        let reads = self.reads_codes.load(std::sync::atomic::Ordering::SeqCst);
        Ok(if code {
            reads.into()
        } else {
            serde_json::Value::Null
        }
        .into())
    }

    fn call_with_progress(
        &self,
        call: hide_node_link::protocol::Call,
        _: std::time::Duration,
        progress: &mut dyn FnMut(serde_json::Value) -> bool,
    ) -> Result<hide_node_link::LinkAnswer, hide_node_link::LinkError> {
        self.asked.lock().unwrap().push(call);
        progress(serde_json::json!({"report": "address", "address": PAGE, "code": "ABCD-123"}));
        while !self.finish.load(std::sync::atomic::Ordering::SeqCst) {
            if !progress(serde_json::json!({"report": "waiting"})) {
                let ended = serde_json::json!({"answer": "failed", "failure": "cancelled"});
                return Ok(ended.into());
            }
            std::thread::yield_now();
        }
        if self.refuses.load(std::sync::atomic::Ordering::SeqCst) {
            let refused = serde_json::json!({"answer": "failed", "failure": "refused"});
            return Ok(refused.into());
        }
        let signed_in = serde_json::json!({"answer": "signed_in", "folder": FOLDER, "who": "me@example.invalid"});
        Ok(signed_in.into())
    }
}

/// The runtime of `listed` with a node that signs in.
fn signing_in() -> (SharedRuntime, Arc<SignsIn>) {
    let node = Arc::new(SignsIn::default());
    let mut runtime = listed();
    runtime.use_own_node(Arc::clone(&node) as _);
    let shared = SharedRuntime::new(runtime);
    shared.lock().unwrap().worker_context = Some(RuntimeWorkerContext {
        runtime: shared.weak(),
        notifier: crate::handle::ChangeNotifier::noop(),
    });
    (shared, node)
}

fn sign_in(shared: &SharedRuntime, payload: serde_json::Value) -> bool {
    let event = serde_json::json!({
        "schema_version": SCHEMA_VERSION, "kind": "agent_account_sign_in", "payload": payload,
    });
    let event = serde_json::to_vec(&event).unwrap();
    shared.lock().unwrap().dispatch_json(&event)
}

fn start_sign_in(shared: &SharedRuntime, request: &str, machine: Option<&str>) {
    let node = shared.lock().unwrap().node.to_string();
    let payload = serde_json::json!({"op": "start", "request_id": request,
        "device_id": machine.unwrap_or(&node), "agent": "claude-code"});
    assert!(sign_in(shared, payload));
}

/// Waits until the sign-in in the slot reads as `state`, one that waits with
/// its page.
fn sign_in_reads(
    shared: &SharedRuntime,
    state: crate::model::AccountSignInState,
) -> crate::model::AccountSignInSnapshot {
    let waits = state == crate::model::AccountSignInState::Waiting;
    let shown = || {
        let runtime = shared.lock().unwrap();
        let shown = runtime.snapshot.status.account_sign_in.clone();
        shown.filter(|shown| shown.state == state && shown.address.is_some() == waits)
    };
    wait_for("the sign-in", || shown().is_some());
    shown().unwrap()
}

fn discards(node: &SignsIn) -> usize {
    let asked = node.asked.lock().unwrap();
    let discard = |call: &&hide_node_link::protocol::Call| matches!(call, hide_node_link::protocol::Call::AccountSignInDiscard { kind, folder } if kind == "claude-code" && folder == FOLDER);
    asked.iter().filter(discard).count()
}

/// The add of the account in `FOLDER`, begun, and what the node said.
fn added(
    runtime: &mut Runtime,
    result: Result<(), &'static str>,
) -> (profiles::Prepared, profiles::Outcome) {
    let (_, outcome) = removal(runtime, result);
    let node = runtime.node.to_string();
    let add = profiles::Change::Add {
        kind: "claude-code".into(),
        name: "me".into(),
        account: Some(hide_agent_adapter::AccountRef::Folder(FOLDER.into())),
        program: None,
        env: Vec::new(),
        default: false,
        shares: false,
        new_account: false,
    };
    let mut job = runtime.prepare_agent_profiles(&node, add, None).unwrap();
    // The test answers it, under the lock a dropped job would take.
    job.settled = true;
    (job, outcome)
}

/// `계정 추가`: the window is told the page, then who signed in and where the
/// account waits. The ordinary add takes it out of the slot; the window that
/// lets go of it has the machine take it away, but never while its add is on
/// the way: only that add's refusal does then, and an add nobody answered
/// takes nothing away.
#[test]
fn a_new_account_waits_for_its_name_or_is_taken_away_again() {
    use crate::model::AccountSignInState::{SignedIn, Waiting};
    let answers = [
        (None, 1),
        (Some(Ok(())), 0),
        (Some(Err(profiles::REFUSED)), 1),
        (Some(Err(profiles::UNANSWERED)), 0),
    ];
    for (adds, taken_away) in answers {
        let (shared, node) = signing_in();
        start_sign_in(&shared, "one", None);
        let waits = sign_in_reads(&shared, Waiting);
        assert_eq!(waits.address.as_deref(), Some(PAGE));
        node.finish.store(true, std::sync::atomic::Ordering::SeqCst);
        let waits = sign_in_reads(&shared, SignedIn);
        assert_eq!(waits.folder.as_deref(), Some(FOLDER));
        assert_eq!(waits.who.as_deref(), Some("me@example.invalid"));
        assert_eq!(waits.address, None);
        // Another change of the machine's profiles holds nothing.
        shared.lock().unwrap().agent_profile_busy = adds.is_none();
        let add = adds.map(|result| added(&mut shared.lock().unwrap(), result));
        let end = serde_json::json!({"op": "end", "request_id": "one"});
        assert!(sign_in(&shared, end));
        let slot = || {
            shared
                .lock()
                .unwrap()
                .snapshot
                .status
                .account_sign_in
                .clone()
        };
        assert_eq!(slot(), None);
        if let Some((job, outcome)) = &add {
            assert_eq!(discards(&node), 0, "its add is on the way");
            shared.lock().unwrap().settle_agent_profiles(job, outcome);
        }
        if taken_away == 1 {
            wait_for("the account's end", || discards(&node) == 1);
        }
        assert_eq!(discards(&node), taken_away);
    }

    // A window that stays: a refused add leaves the account to be named again,
    // and the one that is made takes it out of the slot.
    let (shared, node) = signing_in();
    node.finish.store(true, std::sync::atomic::Ordering::SeqCst);
    start_sign_in(&shared, "one", None);
    sign_in_reads(&shared, SignedIn);
    for (result, waits) in [(Err(profiles::REFUSED), true), (Ok(()), false)] {
        let mut runtime = shared.lock().unwrap();
        let (job, outcome) = added(&mut runtime, result);
        runtime.settle_agent_profiles(&job, &outcome);
        assert_eq!(runtime.snapshot.status.account_sign_in.is_some(), waits);
    }
    assert_eq!(discards(&node), 0);
}

/// A device's account is signed in on the device, by an operator who sits
/// here: the slot carries the page and its code, and hands the device the code
/// they paste. One that is not whole goes nowhere, and one that did not arrive
/// can be pasted again.
#[test]
fn a_devices_account_is_signed_in_with_a_code_between_its_page_and_its_agent() {
    use crate::model::{
        AccountSignInState::{Checking, Failed, SignedIn, Waiting},
        SignInElsewhere,
    };
    use hide_node_link::protocol::Call;
    use std::sync::atomic::Ordering::SeqCst;
    let (shared, here) = signing_in();
    start_sign_in(&shared, "one", Some("device"));
    let refused = sign_in_reads(&shared, Failed);
    assert_eq!(refused.code.as_deref(), Some("machine_unknown"));

    let device = Arc::new(SignsIn::default());
    let ready = hosts::HostPhase::Ready {
        host: Arc::clone(&device) as _,
        platform: "linux x86_64".to_owned(),
        helper_path: None,
        windows_drives: None,
    };
    shared
        .lock()
        .unwrap()
        .device_hosts
        .insert("device".to_owned(), hosts::DeviceHost::new(ready, 1));
    start_sign_in(&shared, "two", Some("device"));
    let waits = sign_in_reads(&shared, Waiting);
    assert_eq!(waits.elsewhere, Some(SignInElsewhere::PasteCode));
    assert_eq!(waits.page_code.as_deref(), Some("ABCD-123"));

    let paste = |code: &str| {
        let paste = serde_json::json!({"op": "code", "request_id": "two", "code": code});
        assert!(sign_in(&shared, paste));
    };
    let why = || {
        let runtime = shared.lock().unwrap();
        let shown = runtime.snapshot.status.account_sign_in.clone().unwrap();
        (shown.state, shown.code)
    };
    paste("abc");
    assert_eq!(why(), (Waiting, Some("code_not_whole".to_owned())));
    paste("abc#def");
    wait_for("the code's way back", || {
        why() == (Waiting, Some("code_unsent".to_owned()))
    });
    device.reads_codes.store(true, SeqCst);
    paste(" abc#def\n");
    assert_eq!(why(), (Checking, None));
    device.finish.store(true, SeqCst);
    assert_eq!(
        sign_in_reads(&shared, SignedIn).folder.as_deref(),
        Some(FOLDER)
    );

    let kind = || "claude-code".to_owned();
    let code = || Call::AccountSignInCode {
        kind: kind(),
        code: "abc#def".to_owned(),
    };
    let start = Call::AccountSignIn {
        kind: kind(),
        elsewhere: true,
    };
    assert_eq!(
        *device.asked.lock().unwrap(),
        [start.clone(), code(), code()]
    );
    assert!(here.asked.lock().unwrap().is_empty());

    // This machine's from a window at another one goes the same way, and a
    // code the agent refuses says so.
    here.reads_codes.store(true, SeqCst);
    here.refuses.store(true, SeqCst);
    let node = shared.lock().unwrap().node.to_string();
    let away = serde_json::json!({"op": "start", "request_id": "two", "device_id": node,
        "agent": "claude-code", "away": true});
    assert!(sign_in(
        &shared,
        serde_json::json!({"op": "end", "request_id": "two"})
    ));

    // An agent whose page never comes back to it signs in with a code on this
    // machine too.
    let grok = serde_json::json!({"op": "start", "request_id": "grok",
        "device_id": shared.lock().unwrap().node.to_string(), "agent": "grok"});
    assert!(sign_in(&shared, grok));
    let waits = sign_in_reads(&shared, Waiting);
    assert_eq!(waits.elsewhere, Some(SignInElsewhere::TypeCode));
    let grok = Call::AccountSignIn {
        kind: "grok".to_owned(),
        elsewhere: true,
    };
    assert_eq!(*here.asked.lock().unwrap(), [grok]);
    here.asked.lock().unwrap().clear();
    let end = serde_json::json!({"op": "end", "request_id": "grok"});
    assert!(sign_in(&shared, end));

    assert!(sign_in(&shared, away));
    let waits = sign_in_reads(&shared, Waiting);
    assert_eq!(waits.elsewhere, Some(SignInElsewhere::PasteCode));
    paste("abc#def");
    assert_eq!(why(), (Checking, None));
    here.finish.store(true, SeqCst);
    let refused = sign_in_reads(&shared, Failed);
    assert_eq!(refused.code.as_deref(), Some("code_refused"));
    assert_eq!(*here.asked.lock().unwrap(), [start, code()]);
}

/// Letting go of a sign-in that waits ends it, and a new start takes its
/// place; an old one's answer never lands on the new one.
#[test]
fn a_new_sign_in_takes_the_place_of_one_that_waits() {
    use crate::model::AccountSignInState::Waiting;
    let (shared, node) = signing_in();
    start_sign_in(&shared, "one", None);
    sign_in_reads(&shared, Waiting);
    start_sign_in(&shared, "two", None);
    assert_eq!(sign_in_reads(&shared, Waiting).request_id, "two");
    let mut runtime = shared.lock().unwrap();
    let late = hide_node_link::account_sign_in::SignInAnswer::SignedIn {
        folder: FOLDER.into(),
        who: None,
    };
    assert!(!runtime.settle_account_sign_in("one", Ok(late)));
    drop(runtime);
    assert!(sign_in(
        &shared,
        serde_json::json!({"op": "end", "request_id": "two"})
    ));
    assert_eq!(discards(&node), 0, "nobody signed in");
}

//! A Conductor's worker starts with the agent item its admission judged
//! (PRD agent-profiles-phase2 D-08, B13): the core picks the item once,
//! under its lock, and the start runs that same item, so a Project
//! settings change between the two cannot start what was not admitted.
//! The same spawn asked again once it has finished answers its worker
//! without judging the item again, as a retry of the same intent does
//! (engineering principle 11), while asking it with other arguments is
//! still a conflict.
//!
//! The spawn runs through the core's delivery path (`prepare_delivery`,
//! then `Prepared::run`) on this machine's fake engine, beside its caller.

use super::beside_spawn::{LOCAL_CHECKOUT, Spawner, local_spawner};
use super::*;
use crate::delivery::Command;
use crate::missions::MissionCommand;
use crate::runtime::delivery::tests::authority;
use serde_json::{Value, json};

/// This machine's kit with Codex on, its built-in default account's hook
/// in place, and one Codex profile, `work` (`p-work`), whose hook is in
/// place too and whose account folder the fake node answers for.
fn work_listed(runtime: &mut Runtime) {
    let node = runtime.node.to_string();
    let mut kit = runtime.kit_state(&node);
    let installed = crate::model::KitPieceSnapshot {
        state: hide_kit::ComponentState::Installed,
        why: None,
        location: None,
        settings: None,
        repairs: false,
    };
    kit.agents = vec![crate::model::KitAgentSnapshot {
        id: "codex".into(),
        label: "Codex".into(),
        availability: hide_kit::Availability::Available,
        enabled: true,
        chosen: false,
        skill: installed.clone(),
        hook: Some(installed.clone()),
        partial: false,
        features: Vec::new(),
        sessions: None,
        update: None,
        doc_url: String::new(),
    }];
    kit.profiles = Some(crate::model::ProfilesSnapshot {
        state: crate::model::ProfilesState::Listed,
        version: 1,
        profiles: vec![crate::model::ProfileSnapshot {
            id: "p-work".into(),
            kind: "codex".into(),
            name: "work".into(),
            account: Some("/accounts/p-work".into()),
            program: None,
            env_keys: Vec::new(),
            empty_env_keys: Vec::new(),
            version: 1,
            program_words: false,
            shares: false,
            install: None,
            folder: None,
            hook: Some(installed),
            skill: None,
            login: None,
            wrapper_folder: false,
            startable: true,
            account_key: Some(hide_agent_adapter::AccountKey::Folder(
                "/accounts/p-work".into(),
            )),
            account_variables: Vec::new(),
        }],
        defaults: Default::default(),
        who: Default::default(),
    });
    runtime.kit_states.insert(node, kit);
}

/// The project at the caller's checkout starts Codex with `profile`.
fn project_picks(runtime: &mut Runtime, profile: &str) {
    let node = runtime.node.to_string();
    let mut record = crate::project_settings::ProjectSettings::new(&node, LOCAL_CHECKOUT);
    record
        .agent_profiles
        .insert("codex".to_owned(), profile.to_owned());
    runtime
        .snapshot
        .ui_state
        .project_settings
        .insert(crate::project_settings::key(&node, LOCAL_CHECKOUT), record);
}

/// The caller `sender` conducts a started mission, with `work` listed on
/// this machine.
fn conducting() -> Spawner {
    conduct(local_spawner())
}

fn conduct(spawner: Spawner) -> Spawner {
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        // The core's delivery path hands its spawn to this fixture's worker.
        runtime.install_delivery_client(spawner.client.clone());
        work_listed(&mut runtime);
        runtime
            .worktree_catalog
            .projects
            .push(crate::model::ProjectWorktreesSnapshot {
                root_path: LOCAL_CHECKOUT.into(),
                ..Default::default()
            });
        let context = authority(&spawner.actor).context;
        for op in [
            json!({"op": "create", "title": "Review the fix"}),
            json!({"op": "plan", "plan": {"nodes": [
                {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "pr"},
            ]}}),
            json!({"op": "start"}),
        ] {
            let op: MissionCommand = serde_json::from_value(op).unwrap();
            runtime
                .mission_command(crate::node::TEST_NODE, "sender", &context, op)
                .unwrap();
        }
    }
    spawner
}

/// The Conductor's reviewer, beside it in its checkout so the fake engine
/// makes no tab, started with `--profile <profile>` or none; beside its
/// caller it has no parent, which the item these tests judge does not read.
fn reviewer(profile: Option<&str>) -> Command {
    Command::Agents {
        command: crate::coordination::Command::Spawn {
            pick: None,
            parent: None,
            machine: None,
            // The name the fake engine shows its started agent under.
            name: "worker".into(),
            intent: "review".into(),
            kind: "codex".into(),
            repo: Some(LOCAL_CHECKOUT.into()),
            branch: Some("topic".into()),
            path: None,
            args: Vec::new(),
            launch: Default::default(),
            task: None,
            brief: None,
            mission: None,
            plan_node: None,
            plan: None,
            beside: true,
            group: None,
            profile: profile.map(str::to_owned),
        },
    }
}

impl Spawner {
    /// The core admits `command` under its lock, `meanwhile` changes the
    /// runtime before the start, and the start runs off the lock.
    fn spawn_mission(
        &self,
        command: Command,
        meanwhile: impl FnOnce(&mut Runtime),
    ) -> Result<Value, String> {
        let prepared = {
            let mut runtime = self.runtime.lock().unwrap();
            let prepared = runtime.prepare_delivery(
                crate::node::TEST_NODE,
                "sender",
                &authority(&self.actor).context,
                None,
                command,
            )?;
            meanwhile(&mut runtime);
            prepared
        };
        prepared.run(Duration::from_secs(10))
    }

    /// The profile the reviewer's start ran with, as its spawn record keeps
    /// it.
    fn started_profile(&self) -> Option<String> {
        let ledger = self.ledger();
        let record = ledger
            .spawns
            .iter()
            .find(|spawn| spawn.intent == "review")
            .expect("the reviewer's spawn");
        assert!(record.completed, "the reviewer started");
        record
            .started_profile
            .as_ref()
            .map(|profile| profile.name.clone())
    }
}

/// The same spawn asked again after its worker started answers that worker,
/// though the profile it named was renamed since: what finished is not
/// judged again, so the name it gave no longer has to resolve. The same
/// intent asked with another profile is still a conflict.
#[test]
fn a_finished_spawn_asked_again_after_its_profile_was_renamed_answers_its_worker() {
    let spawner = conducting();
    let worker = spawner
        .spawn_mission(reviewer(Some("work")), |_| {})
        .expect("the work item starts");
    assert_eq!(spawner.started_profile().as_deref(), Some("work"));
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        let node = runtime.node.to_string();
        let mut kit = runtime.kit_state(&node);
        kit.profiles.as_mut().unwrap().profiles[0].name = "team".into();
        runtime.kit_states.insert(node, kit);
    }
    let again = spawner
        .spawn_mission(reviewer(Some("work")), |_| {})
        .expect("the same spawn answers its worker");
    assert_eq!(again["id"], worker["id"]);
    assert_eq!(spawner.count("start_agent"), 1, "nothing started again");
    assert_eq!(
        spawner.spawn_mission(reviewer(Some("default")), |_| {}),
        Err("intent_conflict".to_owned())
    );
}

/// The same spawn asked again after its worker started on the project's
/// choice answers that worker, though the project has since chosen another
/// item: a finished spawn picks nothing again.
#[test]
fn a_finished_spawn_asked_again_after_the_projects_choice_moved_answers_its_worker() {
    let spawner = conducting();
    let worker = spawner
        .spawn_mission(reviewer(None), |_| {})
        .expect("the default item starts");
    assert_eq!(spawner.started_profile(), None);
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        project_picks(&mut runtime, "p-work");
    }
    let again = spawner
        .spawn_mission(reviewer(None), |_| {})
        .expect("the same spawn answers its worker");
    assert_eq!(again["id"], worker["id"]);
    assert_eq!(spawner.count("start_agent"), 1, "nothing started again");
}

/// The started mission's id and the Conductor's context.
fn mission_id(spawner: &Spawner) -> String {
    let runtime = spawner.runtime.lock().unwrap();
    runtime.missions.book.missions[0].id.clone()
}

/// The Conductor replans the mission's one node with `worker`.
fn plan_worker(spawner: &Spawner, worker: Value) -> Result<Value, String> {
    let mut runtime = spawner.runtime.lock().unwrap();
    let context = authority(&spawner.actor).context;
    let op: MissionCommand = serde_json::from_value(json!({"op": "plan", "plan": {"nodes": [
        {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "pr", "worker": worker},
    ]}}))
    .unwrap();
    runtime
        .mission_command(crate::node::TEST_NODE, "sender", &context, op)
        .map(|(answer, _)| answer)
}

/// The node's planned worker as the book keeps it.
fn kept_worker(spawner: &Spawner) -> Value {
    let runtime = spawner.runtime.lock().unwrap();
    json!(runtime.missions.book.missions[0].blueprint.nodes[0].worker)
}

/// A model a plan names for Codex.
const CODEX_MODEL: &str = "gpt-5.6-luna";

/// A plan names its worker's profile by the name `--profile` takes, and the
/// book keeps that profile's id. A name the machine does not list is refused
/// with the node and the item (PRD agent-profiles-phase2 D-08).
#[test]
fn a_plan_names_its_workers_profile_by_its_name() {
    let spawner = conducting();
    let model = CODEX_MODEL;
    plan_worker(
        &spawner,
        json!({"agent": "codex", "profile": "work", "model": model}),
    )
    .expect("the work item is planned");
    assert_eq!(
        kept_worker(&spawner),
        json!({"agent": "codex", "profile": "p-work", "model": model, "effort": null, "effort_auto": false})
    );
    assert_eq!(
        plan_worker(
            &spawner,
            json!({"agent": "codex", "profile": "nope", "model": model}),
        ),
        Err("mission_profile_unknown\u{1f}fix: Codex · nope".to_owned())
    );
}

/// A mission on a device's project names its workers' profiles as that
/// device lists them, by the name, whatever id the core's machine gives
/// its own profile of the same name; the core's id is no profile there,
/// and its node's worker starts with the device's (with-hide/hide#2589).
#[test]
fn a_plan_on_a_devices_project_takes_the_devices_profile_of_the_name() {
    let spawner = conducting();
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        let mut kit = runtime.kit_state(&runtime.node.to_string());
        let profiles = kit.profiles.as_mut().unwrap();
        profiles.profiles[0].id = "d-work".into();
        runtime.kit_states.insert("dev".into(), kit);
        runtime.missions.book.missions[0].device_id = "dev".into();
    }
    let model = CODEX_MODEL;
    plan_worker(
        &spawner,
        json!({"agent": "codex", "profile": "work", "model": model}),
    )
    .expect("the device's work item is planned");
    assert_eq!(kept_worker(&spawner)["profile"], "d-work");
    assert_eq!(
        plan_worker(
            &spawner,
            json!({"agent": "codex", "profile": "p-work", "model": model}),
        ),
        Err("mission_profile_unknown\u{1f}fix: Codex · p-work".to_owned())
    );
    // The worker's start on the device, named by no `--profile`, picks the
    // device's profile the plan keeps, never the core's of the same name.
    let mission = mission_id(&spawner);
    plan_worker(
        &spawner,
        json!({"agent": "codex", "profile": "work", "model": model}),
    )
    .unwrap();
    let runtime = spawner.runtime.lock().unwrap();
    let request = runtime
        .planned_request(
            &spawner.actor,
            Some("dev"),
            "codex",
            &format!("{mission}:fix"),
        )
        .expect("the device still lists work")
        .expect("the planned worker's start");
    assert_eq!(request.target.profile.0, "d-work");
    drop(runtime);
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        runtime
            .kit_states
            .get_mut("dev")
            .and_then(|kit| kit.profiles.as_mut())
            .unwrap()
            .profiles
            .clear();
        assert_eq!(
            runtime
                .planned_request(
                    &spawner.actor,
                    Some("dev"),
                    "codex",
                    &format!("{mission}:fix")
                )
                .map(|request| request.map(|request| request.target)),
            Err(format!(
                "{}: the plan starts this worker with a profile this machine no longer lists; replan the node with a profile hide agent catalog lists",
                crate::launch::PROFILE_GONE
            )),
            "a device that dropped work refuses the start; the core's work is no stand-in"
        );
    }
}

/// A plan of the built-in default keeps no profile, so its book is the
/// bytes a build before plan profiles wrote and reads.
#[test]
fn a_plan_of_the_built_in_default_keeps_the_bytes_it_kept_before_profiles() {
    let model = CODEX_MODEL;
    let spawner = conducting();
    plan_worker(
        &spawner,
        json!({"agent": "codex", "profile": "default", "model": model}),
    )
    .expect("the default item is planned");
    assert_eq!(
        serde_json::to_string(&kept_worker(&spawner)).unwrap(),
        format!(r#"{{"agent":"codex","model":"{model}","effort":null,"effort_auto":false}}"#),
        "a plan of the built-in default keeps the bytes it kept before profiles"
    );
}

/// The node's worker, started with the node's intent and its brief, with
/// `--profile <profile>` or none.
fn node_worker(mission: &str, profile: Option<&str>) -> Command {
    let mut command = reviewer(profile);
    if let Command::Agents {
        command: crate::coordination::Command::Spawn { intent, brief, .. },
    } = &mut command
    {
        *intent = format!("{mission}:fix");
        *brief = Some("Fix it.".into());
    }
    command
}

/// The profile the node's worker started with, as its spawn record keeps it.
fn node_started_profile(spawner: &Spawner, mission: &str) -> Option<String> {
    let ledger = spawner.ledger();
    let record = ledger
        .spawns
        .iter()
        .find(|spawn| spawn.intent == format!("{mission}:fix"))
        .expect("the worker's spawn");
    assert!(record.completed, "the worker started");
    record
        .started_profile
        .as_ref()
        .map(|profile| profile.name.clone())
}

/// A node's worker started with no `--profile` runs as its plan names it,
/// whatever the project chose (PRD agent-profiles-phase2 D-02).
#[test]
fn a_nodes_worker_named_by_no_profile_starts_as_its_plan_names_it() {
    let spawner = conducting();
    let mission = mission_id(&spawner);
    plan_worker(
        &spawner,
        json!({"agent": "codex", "profile": "work", "model": CODEX_MODEL}),
    )
    .unwrap();
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        project_picks(&mut runtime, "default");
    }
    spawner
        .spawn_mission(node_worker(&mission, None), |_| {})
        .expect("the planned item starts");
    assert_eq!(
        node_started_profile(&spawner, &mission).as_deref(),
        Some("work")
    );
}

/// A `--profile` that differs from the plan is the spawn's own choice.
#[test]
fn a_nodes_worker_named_by_another_profile_starts_with_it() {
    let spawner = conducting();
    let mission = mission_id(&spawner);
    plan_worker(
        &spawner,
        json!({"agent": "codex", "profile": "work", "model": CODEX_MODEL}),
    )
    .unwrap();
    spawner
        .spawn_mission(node_worker(&mission, Some("default")), |_| {})
        .expect("the named default starts");
    assert_eq!(node_started_profile(&spawner, &mission), None);
}

/// `hide mission show` names a planned worker as its item, and a profile
/// the machine no longer lists as gone, so the Conductor reads which
/// account a node runs before it starts.
#[test]
fn mission_show_names_a_planned_workers_item() {
    let spawner = conducting();
    plan_worker(
        &spawner,
        json!({"agent": "codex", "profile": "work", "model": CODEX_MODEL}),
    )
    .unwrap();
    let show = |spawner: &Spawner| {
        let mut runtime = spawner.runtime.lock().unwrap();
        let context = authority(&spawner.actor).context;
        let op: MissionCommand =
            serde_json::from_value(json!({"op": "show", "node": "fix"})).unwrap();
        runtime
            .mission_command(crate::node::TEST_NODE, "sender", &context, op)
            .unwrap()
            .0
    };
    let shown = show(&spawner);
    assert_eq!(shown["node"]["worker"]["item"], "Codex · work");
    assert!(shown["node"]["worker"]["profile_gone"].is_null());
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        let node = runtime.node.to_string();
        let mut kit = runtime.kit_state(&node);
        kit.profiles.as_mut().unwrap().profiles.clear();
        runtime.kit_states.insert(node, kit);
    }
    let shown = show(&spawner);
    assert_eq!(shown["node"]["worker"]["item"], "Codex");
    assert_eq!(shown["node"]["worker"]["profile_gone"], true);
}

/// A Conductor running `Codex · work` whose plan names its Codex worker with
/// no profile starts that worker on the built-in default, as the plan shows
/// it, rather than handing it its own profile as a spawn outside a plan
/// does (PRD agent-profiles-phase2 D-02).
#[test]
fn a_nodes_worker_planned_on_the_default_does_not_take_its_conductors_profile() {
    let spawner = conducting();
    let mission = mission_id(&spawner);
    plan_worker(&spawner, json!({"agent": "codex", "model": CODEX_MODEL})).unwrap();
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        let actor = spawner.actor.clone();
        runtime.snapshot.ui_state.pane_launches.insert(
            actor.pane_id.clone(),
            crate::model::PaneLaunch {
                pending: false,
                start: 0,
                kind: "codex".into(),
                name: actor.name.clone(),
                choice: Default::default(),
                session: None,
                profile: Some(crate::launch::LaunchProfile {
                    id: hide_agent_adapter::ProfileId("p-work".into()),
                    name: "work".into(),
                    account: hide_agent_adapter::AccountKey::Folder("/accounts/p-work".into()),
                }),
            },
        );
        assert_eq!(
            runtime.caller_launch_profile(&actor, "codex"),
            crate::launch::Parent::Profile(crate::launch::LaunchProfile {
                id: hide_agent_adapter::ProfileId("p-work".into()),
                name: "work".into(),
                account: hide_agent_adapter::AccountKey::Folder("/accounts/p-work".into()),
            }),
            "the Conductor runs work, which a spawn outside a plan would hand down"
        );
    }
    spawner
        .spawn_mission(node_worker(&mission, None), |_| {})
        .expect("the planned default starts");
    assert_eq!(node_started_profile(&spawner, &mission), None);
}

/// Codex's default account, or `work`'s, is at its five-hour limit, and Codex
/// may go on in another by itself.
fn at_its_limit(runtime: &mut Runtime, account: &str) {
    use crate::usage::model::*;
    let on = json!({"op": "enable", "agent": "codex", "enabled": true});
    assert!(runtime.set_auto_switch(serde_json::from_value(on).unwrap()));
    let limits = |of: &str| Cell::Reading {
        value: LimitReading {
            windows: vec![WindowReading {
                kind: WindowKind::FiveHour,
                scope: Scope::All,
                outcome: WindowOutcome::Open {
                    used_percent: if of == account { 100.0 } else { 20.0 },
                    resets_at_s: unix_milliseconds() / 1000 + 3_600,
                },
            }],
        },
        freshness: Freshness::Fresh,
        observed_at_ms: 0,
    };
    runtime.ingest_usage(vec![AgentUsage {
        agent: "codex".to_owned(),
        limits: limits("default"),
        consumption: Cell::Unsupported,
        profiles: vec![ProfileUsage {
            id: "p-work".to_owned(),
            shared: false,
            limits: Some(limits("work")),
        }],
    }]);
}

/// Operator decision 2026-12-30: a node's worker whose plan names no account
/// starts in the next one while the default is all but used up; one whose plan
/// names it, or that opens a conversation, starts in its own.
#[test]
fn a_nodes_worker_starts_in_the_next_account_while_the_default_is_all_but_used_up() {
    for (plan, spent, args, started) in [
        (
            json!({"agent": "codex", "model": CODEX_MODEL}),
            "default",
            None,
            Some("work"),
        ),
        (
            json!({"agent": "codex", "model": CODEX_MODEL}),
            "default",
            Some("resume"),
            None,
        ),
        (
            json!({"agent": "codex", "profile": "work", "model": CODEX_MODEL}),
            "work",
            None,
            Some("work"),
        ),
    ] {
        let spawner = conducting();
        let mission = mission_id(&spawner);
        plan_worker(&spawner, plan.clone()).unwrap();
        at_its_limit(&mut spawner.runtime.lock().unwrap(), spent);
        let mut command = node_worker(&mission, None);
        if let Command::Agents {
            command: crate::coordination::Command::Spawn { args: words, .. },
        } = &mut command
        {
            words.extend(args.map(str::to_owned));
        }
        spawner.spawn_mission(command, |_| {}).unwrap();
        assert_eq!(
            node_started_profile(&spawner, &mission).as_deref(),
            started,
            "{plan} {args:?}"
        );
    }
}

/// Any other spawn gives way the same, but one that names its account, or
/// whose own words may open a conversation only that account holds.
#[test]
fn a_spawn_starts_in_the_next_account_while_its_own_is_all_but_used_up() {
    for (profile, args, started) in [
        (None, None, Some("work")),
        (Some("default"), None, None),
        (None, Some("resume"), None),
    ] {
        let spawner = conducting();
        at_its_limit(&mut spawner.runtime.lock().unwrap(), "default");
        let mut command = reviewer(profile);
        if let Command::Agents {
            command: crate::coordination::Command::Spawn { args: words, .. },
        } = &mut command
        {
            words.extend(args.map(str::to_owned));
        }
        spawner.spawn_mission(command, |_| {}).unwrap();
        assert_eq!(
            spawner.started_profile().as_deref(),
            started,
            "{profile:?} {args:?}"
        );
    }
}

/// This machine's profile `p-work` now goes by `name`, or is gone for none.
fn work_becomes(spawner: &Spawner, name: Option<&str>) {
    let mut runtime = spawner.runtime.lock().unwrap();
    let node = runtime.node.to_string();
    let mut kit = runtime.kit_state(&node);
    let profiles = &mut kit.profiles.as_mut().unwrap().profiles;
    match name {
        Some(name) => profiles[0].name = name.into(),
        None => profiles.clear(),
    }
    runtime.kit_states.insert(node, kit);
}

/// A node that started keeps the profiles its worker and its reviewer were
/// planned with: the plan file it was planned from, asked again after `work`
/// was renamed and after it was removed, is taken, and the book still names
/// `p-work` for both.
#[test]
fn a_started_nodes_replan_keeps_its_profiles_after_one_is_renamed_or_removed() {
    let spawner = conducting();
    let worked = json!({"agent": "codex", "profile": "work", "model": CODEX_MODEL});
    let replan = |spawner: &Spawner| {
        let mut runtime = spawner.runtime.lock().unwrap();
        let context = authority(&spawner.actor).context;
        let op: MissionCommand = serde_json::from_value(json!({"op": "plan", "plan": {"nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "pr",
             "worker": worked, "checks": [{"as": "review", "by": [worked]}]},
        ]}}))
        .unwrap();
        runtime
            .mission_command(crate::node::TEST_NODE, "sender", &context, op)
            .map(|_| ())
    };
    let kept = |spawner: &Spawner| {
        let runtime = spawner.runtime.lock().unwrap();
        let node = runtime.missions.book.missions[0].node_at(0);
        let reviewer = node
            .criteria
            .iter()
            .find(|line| line.key == "review")
            .and_then(|line| line.checkers.first())
            .map(|checker| checker.worker.profile.clone());
        (node.plan.worker.as_ref().unwrap().profile.clone(), reviewer)
    };
    let work = Some(hide_agent_adapter::ProfileId("p-work".into()));
    replan(&spawner).expect("the work worker and reviewer are planned");
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        let context = authority(&spawner.actor).context;
        let op: MissionCommand = serde_json::from_value(
            json!({"op": "node", "node": "fix", "patch": {"status": "working"}}),
        )
        .unwrap();
        runtime
            .mission_command(crate::node::TEST_NODE, "sender", &context, op)
            .expect("the node starts");
    }
    work_becomes(&spawner, Some("team"));
    replan(&spawner).expect("a started node's renamed profile does not refuse the replan");
    assert_eq!(kept(&spawner), (work.clone(), Some(work.clone())));
    work_becomes(&spawner, None);
    replan(&spawner).expect("a started node's removed profile does not refuse the replan");
    assert_eq!(kept(&spawner), (work.clone(), Some(work)));
}

/// The node's worker started with no `--profile` answers that same worker
/// when the same command is asked again: after `work` was renamed, after it
/// was removed, and after the plan moved the node to the built-in default,
/// nothing starts again. Asked with a `--profile` it did not send, the same
/// intent is still a conflict.
#[test]
fn a_nodes_worker_asked_again_answers_its_worker_after_its_profile_or_plan_moved() {
    let spawner = conducting();
    let mission = mission_id(&spawner);
    plan_worker(
        &spawner,
        json!({"agent": "codex", "profile": "work", "model": CODEX_MODEL}),
    )
    .unwrap();
    let worker = spawner
        .spawn_mission(node_worker(&mission, None), |_| {})
        .expect("the planned item starts");
    assert_eq!(
        node_started_profile(&spawner, &mission).as_deref(),
        Some("work")
    );
    let again = |spawner: &Spawner| {
        spawner
            .spawn_mission(node_worker(&mission, None), |_| {})
            .map(|answer| answer["id"].clone())
    };
    work_becomes(&spawner, Some("team"));
    assert_eq!(again(&spawner), Ok(worker["id"].clone()), "after a rename");
    work_becomes(&spawner, None);
    assert_eq!(again(&spawner), Ok(worker["id"].clone()), "after a removal");
    plan_worker(&spawner, json!({"agent": "codex", "model": CODEX_MODEL}))
        .expect("the node moves to the built-in default");
    assert_eq!(again(&spawner), Ok(worker["id"].clone()), "after a replan");
    assert_eq!(spawner.count("start_agent"), 1, "nothing started again");
    assert_eq!(
        spawner.spawn_mission(node_worker(&mission, Some("default")), |_| {}),
        Err("intent_conflict".to_owned())
    );
}

/// This machine's node for a mission spawn into real repositories: the
/// host's own answers for what Git says of a folder, the engine's own shell
/// and an installed program for the rest of the start. It measures no
/// worktree (`Call::Worktrees`): a spawn needs only the folder's origin, and
/// measuring a repository of many worktrees takes the better part of a minute.
///
/// `before_origins` is a node of a build whose path facts did not name the
/// origin yet: a spawn reads it with the repository's worktrees there.
struct RealGit {
    env: hide_host::serve::Env,
    before_origins: bool,
}

impl RealGit {
    fn new() -> Self {
        Self {
            env: hide_host::serve::Env::standalone(None),
            before_origins: false,
        }
    }
}

impl crate::node_access::NodeLink for RealGit {
    fn call(
        &self,
        call: hide_node_link::protocol::Call,
        _timeout: Duration,
    ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
        use crate::node_access::{LinkAnswer, LinkError};
        use hide_node_link::protocol::Call;
        let handled =
            |call| hide_host::serve::handle_in(call, &self.env).map_err(LinkError::Refused);
        match call {
            Call::PathFacts { .. } => handled(call).map(|mut facts| {
                if self.before_origins {
                    facts.as_object_mut().unwrap().remove("origins").unwrap();
                }
                LinkAnswer::Parsed(facts)
            }),
            Call::Worktrees { .. } if self.before_origins => handled(call).map(LinkAnswer::Parsed),
            Call::Repository { .. } | Call::Git { .. } => handled(call).map(LinkAnswer::Parsed),
            Call::ShellIntegration => Ok(LinkAnswer::Parsed(
                json!({"command": ["/bin/sh"], "readiness": "plain", "env": {}}),
            )),
            Call::AgentInstalled { .. } => Ok(LinkAnswer::Parsed(json!("program"))),
            Call::AgentTrust { .. } => Ok(LinkAnswer::Parsed(Value::Null)),
            _ => Err(LinkError::NotConnected(
                "this node answers only a spawn's Git reads".to_owned(),
            )),
        }
    }
}

fn git_in(dir: &std::path::Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// A repository at `dir` on `main` with one commit, whose HEAD it answers.
fn repository(dir: &std::path::Path) -> String {
    std::fs::create_dir_all(dir).unwrap();
    git_in(dir, &["init", "-q", "-b", "main"]);
    git_in(dir, &["config", "user.name", "Fixture"]);
    git_in(dir, &["config", "user.email", "fixture@example.invalid"]);
    git_in(dir, &["config", "commit.gpgsign", "false"]);
    git_in(dir, &["commit", "-q", "--allow-empty", "-m", "a"]);
    git_in(dir, &["rev-parse", "HEAD"])
}

#[test]
fn a_node_worker_of_a_home_without_a_destination_refuses_an_uncatalogued_repository() {
    let folder = tempfile::tempdir().unwrap();
    let home = super::mission_repos::repository(&folder.path().join("home"));
    let other = super::mission_repos::repository(&folder.path().join("other"));
    let spawner = conducting();
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        let node = Arc::new(RealGit::new());
        runtime.live.as_mut().unwrap().node = node.clone();
        runtime.own_node = node;
        let mission = &mut runtime.missions.book.missions[0];
        mission.project.clone_from(&home);
        mission.blueprint.destination = None;
    }
    let mut worker = node_worker(&mission_id(&spawner), None);
    let Command::Agents {
        command:
            crate::coordination::Command::Spawn {
                repo,
                branch,
                parent,
                beside,
                ..
            },
    } = &mut worker
    else {
        unreachable!()
    };
    *repo = Some(other.clone());
    *branch = Some("fix".into());
    *parent = Some("here".into());
    *beside = false;
    let refusal = spawner.spawn_mission(worker, |_| {}).unwrap_err();
    assert!(
        refusal.starts_with("mission_other_repository")
            && refusal.contains(&home)
            && refusal.contains(&other),
        "{refusal}"
    );
    assert!(spawner.ledger().spawns.is_empty());
    assert_eq!(spawner.count("create_worktree"), 0);
}

#[test]
fn a_device_spawn_reads_the_new_origin_before_reusing_a_folders_host_id() {
    for before_origins in [false, true] {
        spawns_by_the_origin_read_now(before_origins);
    }
}

fn spawns_by_the_origin_read_now(before_origins: bool) {
    use super::missions::{DEVICE, repository_read};
    let dir = tempfile::tempdir().unwrap();
    let root = super::mission_repos::repository(dir.path());
    git_in(
        dir.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/acme/project.git",
        ],
    );
    let spawner = conduct(super::beside_spawn::caller_here_with_device());
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        runtime.device_hosts.insert(
            DEVICE.into(),
            hosts::DeviceHost::new(
                hosts::HostPhase::Ready {
                    host: Arc::new(RealGit {
                        before_origins,
                        ..RealGit::new()
                    }),
                    platform: "macos aarch64".into(),
                    helper_path: Some("/fake/hided".into()),
                    windows_drives: None,
                },
                1,
            ),
        );
        runtime.github = repository_read(LOCAL_CHECKOUT, Some("R_3"));
        runtime.device_worktrees.entry(DEVICE.into()).or_default();
    }
    let spawn = || {
        let mut worker = node_worker(&mission_id(&spawner), None);
        let Command::Agents {
            command:
                crate::coordination::Command::Spawn {
                    machine,
                    repo,
                    parent,
                    beside,
                    ..
                },
        } = &mut worker
        else {
            unreachable!()
        };
        *machine = Some(DEVICE.into());
        *repo = Some(root.clone());
        *parent = Some("here".into());
        *beside = false;
        spawner.spawn_mission(worker, |_| {})
    };
    assert_eq!(spawn().unwrap_err(), "mission_projects_loading");
    let request = || {
        spawner
            .runtime
            .lock()
            .unwrap()
            .device_github_request(DEVICE, std::time::Instant::now())
    };
    let first = request();
    assert_eq!(first.projects.len(), 1);
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        runtime.ingest_device_github(DEVICE, &first, repository_read(&root, Some("R_3")));
        assert_eq!(
            runtime.mission_folder_read(DEVICE, &root),
            crate::runtime::missions::FolderRead::Id("R_3".into())
        );
    }
    git_in(
        dir.path(),
        &[
            "remote",
            "set-url",
            "origin",
            "https://github.com/fork/project.git",
        ],
    );
    assert_eq!(spawn().unwrap_err(), "mission_projects_loading");
    let next = request();
    assert_eq!(
        next.projects[0]
            .place
            .as_place()
            .unwrap()
            .stored_name()
            .as_deref(),
        Some("fork/project")
    );
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        // A late answer about the first origin cannot authorize a bind.
        runtime.ingest_device_github(DEVICE, &first, repository_read(&root, Some("R_3")));
        assert_eq!(
            runtime.mission_folder_read(DEVICE, &root),
            crate::runtime::missions::FolderRead::Unread
        );
        let mut fork = repository_read(&root, Some("R_9"));
        let (host, repository) = crate::code_host::CodeHosts::STANDARD
            .repository("fork/project")
            .unwrap();
        fork.projects[0].repository = Some(crate::model::RepositoryIdentity {
            id: Some("R_9".into()),
            ..crate::model::RepositoryIdentity::named(host.unit(), repository)
        });
        runtime.ingest_device_github(DEVICE, &next, fork);
    }
    let refusal = spawn().unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refusal).0,
        "mission_machine_no_repository"
    );
    git_in(dir.path(), &["remote", "remove", "origin"]);
    let refusal = spawn().unwrap_err();
    assert!(refusal.contains("origin"), "{refusal}");
    assert!(request().projects.is_empty());

    // The folder can become a listed project between requests. A listed
    // row from the previous checkout cannot vouch for a replacement either.
    git_in(
        dir.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/fork/project.git",
        ],
    );
    for catalog_first in [false, true] {
        let first = {
            let mut runtime = spawner.runtime.lock().unwrap();
            super::mission_repos::list_origin(&mut runtime, &root, "acme/project");
            let first = runtime.device_github_request(DEVICE, std::time::Instant::now());
            runtime.ingest_device_github(DEVICE, &first, repository_read(&root, Some("R_3")));
            assert_eq!(
                runtime.mission_folder_read(DEVICE, &root),
                crate::runtime::missions::FolderRead::Id("R_3".into())
            );
            if catalog_first {
                super::mission_repos::list_origin(&mut runtime, &root, "fork/project");
            }
            first
        };
        assert_eq!(spawn().unwrap_err(), "mission_projects_loading");
        let next = request();
        assert_eq!(
            next.projects[0]
                .place
                .as_place()
                .unwrap()
                .stored_name()
                .as_deref(),
            Some("fork/project")
        );
        let mut runtime = spawner.runtime.lock().unwrap();
        runtime.ingest_device_github(DEVICE, &first, repository_read(&root, Some("R_3")));
        assert_eq!(
            runtime.mission_folder_read(DEVICE, &root),
            crate::runtime::missions::FolderRead::Unread
        );
        runtime.ingest_device_github(DEVICE, &next, repository_read(&root, Some("R_9")));
        drop(runtime);
        assert_eq!(
            crate::coordination::split_refusal(&spawn().unwrap_err()).0,
            "mission_machine_no_repository"
        );
    }
    assert!(spawner.ledger().spawns.is_empty());
}

/// with-hide/hide#2634, as reported: the mission's destination is a branch
/// only the project's folder has, and that folder has another branch out at
/// another commit. A node's worker named another repository is refused with
/// nothing reserved; the same intent with the project's folder, spelled
/// another way, is the worker's spawn, and its new worktree stands at the
/// destination's commit, not the folder's.
#[test]
fn a_node_worker_starts_at_its_local_only_destination_in_any_spelling_of_the_project() {
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("project");
    let other = folder.path().join("other");
    repository(&project);
    repository(&other);
    git_in(&project, &["switch", "-q", "-c", "hide/base"]);
    git_in(
        &project,
        &["commit", "-q", "--allow-empty", "-m", "destination"],
    );
    let destination = git_in(&project, &["rev-parse", "HEAD"]);
    git_in(&project, &["switch", "-q", "-c", "fix/followups", "main"]);
    git_in(
        &project,
        &["commit", "-q", "--allow-empty", "-m", "conductor"],
    );
    let made = folder.path().join("made");
    let engine = {
        let (project, made) = (project.clone(), made.clone());
        FakeEngine::start(move |method, params| match method {
            "worktree_path" => reply(None::<String>),
            // The engine makes the worktree as its own does: `worktree add
            // -b`, from the start the spawn named, else the folder's HEAD.
            "create_worktree" => {
                let branch = params["branch"].as_str().unwrap();
                let mut add = vec![
                    "worktree",
                    "add",
                    "-q",
                    "-b",
                    branch,
                    made.to_str().unwrap(),
                ];
                if let Some(base) = params["base"].as_str() {
                    add.push(base);
                }
                git_in(&project, &add);
                reply(crate::engine::CreatedWorktree {
                    tab_label: "fix".into(),
                    workspace_id: "w3".into(),
                    tab_id: "w3:t1".into(),
                    pane_id: "w3:p1".into(),
                    path: made.to_str().unwrap().to_owned(),
                    branch: Some(branch.to_owned()),
                })
            }
            // Where the worktree stands is all this test reads.
            _ => refused("internal_error", "the test stops the start here"),
        })
    };
    let spawner = conducting();
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        let node: Arc<dyn crate::node_access::NodeLink> = Arc::new(RealGit::new());
        runtime.live = Some(live::LiveContext {
            socket_path: engine.scope(),
            runtime: std::sync::Weak::new(),
            notifier: crate::handle::ChangeNotifier::noop(),
            engine: engine.engine(),
            node: node.clone(),
        });
        runtime.own_node = node;
        let mission = &mut runtime.missions.book.missions[0];
        mission.project = hide_platform::path::to_wire(
            &hide_platform::fs::identity::canonical(&project).unwrap(),
        )
        .unwrap();
        mission.blueprint.destination = Some("hide/base".into());
    }
    let intent = format!("{}:fix", mission_id(&spawner));
    let worker = |repo: String| Command::Agents {
        command: crate::coordination::Command::Spawn {
            pick: None,
            parent: Some("here".into()),
            machine: None,
            name: "worker".into(),
            intent: intent.clone(),
            kind: "codex".into(),
            repo: Some(repo),
            branch: Some("hide/fix".into()),
            path: None,
            args: Vec::new(),
            launch: Default::default(),
            task: None,
            brief: Some("Fix it".into()),
            mission: None,
            plan_node: None,
            plan: None,
            beside: false,
            group: None,
            profile: None,
        },
    };
    let elsewhere = spawner
        .spawn_mission(worker(other.to_str().unwrap().to_owned()), |_| {})
        .unwrap_err();
    assert!(
        elsewhere.starts_with("mission_other_repository"),
        "{elsewhere}"
    );
    assert!(
        spawner
            .ledger()
            .spawns
            .iter()
            .all(|spawn| spawn.intent != intent),
        "the refusal reserved nothing"
    );
    assert!(!made.exists());
    let spelled = format!("{}{}.", project.display(), std::path::MAIN_SEPARATOR);
    let started = spawner.spawn_mission(worker(spelled), |_| {});
    assert!(
        !matches!(&started, Err(reason) if reason == "intent_conflict" || reason.starts_with("mission_other_repository")),
        "{started:?}"
    );
    assert_eq!(git_in(&made, &["rev-parse", "HEAD"]), destination);
}

#[test]
fn a_windowless_device_spawn_reads_listed_clones_before_admission_and_auto_selection() {
    use super::missions::{DEVICE, DEVICE_ROOT, repository_read};
    for named in [true, false] {
        let spawner = conduct(super::beside_spawn::caller_here_with_device());
        let mission = mission_id(&spawner);
        let mut runtime = spawner.runtime.lock().unwrap();
        runtime.github = repository_read(LOCAL_CHECKOUT, Some("R_3"));
        runtime.device_worktrees.entry(DEVICE.into()).or_default();
        super::mission_repos::list_origin(&mut runtime, DEVICE_ROOT, "acme/project");
        let prepare = |runtime: &mut Runtime| {
            let mut worker = node_worker(&mission, None);
            let Command::Agents {
                command:
                    crate::coordination::Command::Spawn {
                        machine,
                        repo,
                        parent,
                        beside,
                        ..
                    },
            } = &mut worker
            else {
                unreachable!()
            };
            *machine = Some(DEVICE.into());
            *repo = named.then(|| DEVICE_ROOT.into());
            *parent = Some("here".into());
            *beside = false;
            runtime
                .prepare_delivery(
                    crate::node::TEST_NODE,
                    "sender",
                    &authority(&spawner.actor).context,
                    None,
                    worker,
                )
                .map(|_| ())
        };
        assert_eq!(
            prepare(&mut runtime).unwrap_err(),
            "mission_projects_loading"
        );
        let now = std::time::Instant::now();
        let request = runtime
            .github_background_request(Some(DEVICE), now)
            .expect("a registered clone needs a first read too");
        assert_eq!(request.projects.len(), 1);
        assert_eq!(request.projects[0].root, std::path::Path::new(DEVICE_ROOT));
        runtime.ingest_device_github(DEVICE, &request, repository_read(DEVICE_ROOT, Some("R_3")));
        if named {
            // A later catalog refresh and a different host read displace
            // the full project before the original command is repeated.
            super::mission_repos::list_origin(&mut runtime, DEVICE_ROOT, "acme/project");
            super::node_issues::fill_device_project_limit(&mut runtime, DEVICE);
            runtime.read_spawn_folder(
                DEVICE,
                "/y",
                Some("https://github.com/acme/other.git".into()),
            );
            let other = runtime
                .github_background_request(Some(DEVICE), now)
                .unwrap();
            assert_eq!(other.projects.len(), 1);
            runtime.ingest_device_github(DEVICE, &other, repository_read("/y", Some("R_4")));
            assert!(runtime.github_project_on(DEVICE, DEVICE_ROOT).is_none());
        }
        prepare(&mut runtime).expect("the same command now passes admission");
        assert_eq!(
            runtime
                .node_worker_place(&spawner.actor, Some(DEVICE), &format!("{mission}:fix"))
                .unwrap()
                .as_deref(),
            Some(DEVICE_ROOT)
        );
        assert!(
            runtime
                .github_background_request(Some(DEVICE), now)
                .is_none()
        );
    }
}

#[test]
fn a_windowless_device_spawn_keeps_its_request_when_the_catalog_catches_up() {
    use super::missions::{DEVICE, DEVICE_ROOT};
    let spawner = conduct(super::beside_spawn::caller_here_with_device());
    let mut runtime = spawner.runtime.lock().unwrap();
    runtime.device_worktrees.entry(DEVICE.into()).or_default();
    runtime.read_spawn_folder(
        DEVICE,
        DEVICE_ROOT,
        Some("https://github.com/acme/project.git".into()),
    );
    super::mission_repos::list_origin(&mut runtime, DEVICE_ROOT, "acme/project");
    let request = runtime
        .github_background_request(Some(DEVICE), std::time::Instant::now())
        .unwrap();
    assert_eq!(request.projects[0].root, std::path::Path::new(DEVICE_ROOT));
}

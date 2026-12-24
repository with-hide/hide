//! A Hide Bot thread conducts the mission it makes itself (PRD
//! bot-thread-conductor D-20, D-21, D-09, D-11): its seat's credential makes,
//! plans and starts the mission in the project its spawns go to, fixed from
//! then on, and the Conductor record is the thread; what only the operator
//! answers (a gate's pass or fix, a decision's answer) is never the
//! thread's, and a session the thread started makes or takes no mission.

use super::*;
use crate::runtime::desk::test_desk_caller;

/// Thread 1 of the default bot, whose agent session is `thread-session`,
/// sits in seat 0 with its process open on that session; the bot's default
/// project is the fixture's, this machine's projects are read, and the
/// ledger, as the core installs it, holds the thread's registration
/// (`agent-9`, which hided makes before a thread's create) beside the
/// fixture's panes, whose `recipient` and `reviewer` the thread started.
fn thread_seat(runtime: &mut Runtime) -> u64 {
    thread_seat_for(runtime, None)
}

fn thread_seat_for(runtime: &mut Runtime, bot: Option<&str>) -> u64 {
    runtime.snapshot.git_worktrees_loading = false;
    let thread = runtime.test_bot_thread(bot, "thread-session", &[], 1, 0);
    runtime.open_test_desk();
    runtime.test_desk_seat_session(crate::desk::AdapterId::CLAUDE, "thread-session", None);
    runtime.test_bot_project(Some(("workspace", PROJECT)));
    with_worker_and_reviewer(runtime);
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    let actor = Actor::desk_thread(thread, crate::node::TEST_NODE);
    let mut record = ledger.agents[0].clone();
    record.id = "agent-9".into();
    record.name = Some(actor.name.clone());
    record.session = actor.name.clone();
    record.instance = actor.pane_id.clone();
    record.pane = actor.pane_id.clone();
    record.parent = None;
    record.actor = actor;
    for worker in &mut ledger.agents[1..] {
        worker.parent = Some("agent-9".into());
    }
    ledger.agents.push(record);
    runtime.hide_started = crate::coordination::started::hide_started(&ledger);
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    thread
}

/// The fixture's pane rows, each with the Hide Bot owner the core lays on it
/// (`Runtime::lay_bot_work`).
fn rows_owned(runtime: &mut Runtime, rows: &[(&str, Option<crate::model::BotOwner>)]) {
    runtime.snapshot.navigator.agents = rows
        .iter()
        .map(|(pane, owner)| {
            let mut row = crate::sidebar::project_agents(
                serde_json::from_value(json!({"agents": [{
                    "pane_id": pane, "agent": "codex", "agent_status": "idle",
                    "state_change_seq": 1,
                }]}))
                .unwrap(),
            )
            .agents
            .remove(0);
            row.bot_owner = owner.clone();
            row
        })
        .collect();
}

/// A `hide mission` command from the seat's process, as hided hands it on.
fn by_thread(runtime: &mut Runtime, command: Value) -> Result<(Value, bool), String> {
    let node = crate::node::TEST_NODE;
    runtime.mission_command(
        node,
        &test_desk_caller(),
        &crate::desk::desk_context(node),
        serde_json::from_value(command).unwrap(),
    )
}

fn code(refused: &str) -> &str {
    crate::coordination::split_refusal(refused).0
}

/// D-20, B1, B2: the thread makes, plans and starts its mission in its
/// bot's default project, at the project's own folder, and conducts it as
/// itself: its registration, its agent session and the thread's number on
/// `hide mission show`. A project a later message names moves neither the
/// mission nor where the thread's sessions for it start.
#[test]
fn a_thread_makes_its_mission_in_its_project_and_conducts_it_as_itself() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let thread = thread_seat(&mut runtime);
    by_thread(
        &mut runtime,
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_eq!(
        (
            mission.project.as_str(),
            mission.checkout_path.as_str(),
            mission.workspace_id.as_str()
        ),
        (PROJECT, PROJECT, "workspace")
    );
    let conductor = &mission.conductor;
    assert_eq!(
        conductor.actor,
        Actor::desk_thread(thread, crate::node::TEST_NODE)
    );
    assert_eq!(conductor.agent_id.as_deref(), Some("agent-9"));
    assert_eq!(
        conductor
            .session
            .as_ref()
            .map(|session| session.session_id.as_str()),
        Some("thread-session")
    );
    assert_eq!(
        (conductor.profile.as_ref(), conductor.profile_unknown),
        (None, false)
    );
    assert_eq!(
        runtime
            .mission_view_of("mission-1")
            .unwrap()
            .conductor
            .thread
            .map(|opens| opens.thread),
        Some(thread)
    );
    by_thread(&mut runtime, criteria_plan()).unwrap();
    by_thread(&mut runtime, json!({"op": "start"})).unwrap();
    assert_eq!(
        runtime.missions.book.get("mission-1").unwrap().status,
        MissionStatus::Running
    );
    let actor = Actor::desk_thread(thread, crate::node::TEST_NODE);
    assert!(
        runtime
            .mission_spawn_admission(&actor, None, "mission-1:fix", true)
            .unwrap()
            .is_some(),
        "the thread's spawn for a node is its mission's"
    );

    // The operator's newest message names another registered project: the
    // mission's sessions still start in its own.
    let mut api = runtime.snapshot.navigator.workspaces[0].clone();
    api.id = "ws-api".into();
    api.path = "/work/api".into();
    api.checkouts[0].path = "/work/api".into();
    api.checkouts[0].workspace_id = "ws-api".into();
    runtime.snapshot.navigator.workspaces.push(api);
    let conversation = runtime.test_conversation_of(thread);
    let id = conversation.next_id();
    conversation.push(crate::model::DeskItem::User {
        id,
        text: "@project(/work/api api) next".into(),
        at_ms: 2,
        mentions: vec![crate::model::DeskMention {
            kind: crate::model::DeskMentionKind::Project,
            id: "/work/api".into(),
            name: "api".into(),
        }],
        attachments: Vec::new(),
        author: Default::default(),
        intent: None,
        spoken: false,
        call: None,
    });
    assert_eq!(
        runtime.desk_bot_place(&actor, None).as_deref(),
        Some(PROJECT)
    );
    assert_eq!(
        runtime.missions.book.get("mission-1").unwrap().project,
        PROJECT
    );
}

#[test]
fn an_unavailable_project_is_not_an_invitation_to_use_the_bot_folder() {
    for choice in ["temporary", "another device", "missing default"] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        runtime.test_dirs.push(scratch_dir("selected-mission"));
        runtime.test_make_bot("b3", "Reports");
        let thread = thread_seat(&mut runtime);
        if choice == "missing default" {
            runtime.test_bot_project(Some(("gone", "/gone")));
        } else {
            runtime.test_bot_project(None);
            let row = &mut runtime.snapshot.navigator.workspaces[0];
            if choice == "temporary" {
                row.registered = false;
            } else {
                row.device_id = "another-machine".into();
            }
            let path = row.path.clone();
            let conversation = runtime.test_conversation_of(thread);
            let id = conversation.next_id();
            conversation.push(crate::model::DeskItem::User {
                id,
                text: "Investigate".into(),
                at_ms: 2,
                mentions: vec![crate::model::DeskMention {
                    kind: crate::model::DeskMentionKind::Project,
                    id: path,
                    name: "selected".into(),
                }],
                attachments: Vec::new(),
                author: Default::default(),
                intent: None,
                spoken: false,
                call: None,
            });
        }
        assert_eq!(
            by_thread(&mut runtime, json!({"op":"create","title":"Report"})).unwrap_err(),
            "mission_thread_project_unknown",
            "{choice}"
        );
        assert!(runtime.missions.book.missions.is_empty());
    }
}

/// The same repository check applies to a pane and a thread, including
/// absolute paths into another bot's private folder.
#[test]
fn only_git_repositories_outside_desk_can_be_named_by_a_mission_node() {
    use crate::runtime::tests::mission_repos::repository;

    let dir = scratch_dir("mission-repositories");
    let root = hide_platform::fs::identity::canonical(dir.path()).unwrap();
    let state = tempfile::tempdir_in(&root).unwrap();
    let other = repository(&state.path().join("desk/bots/b3/nested"));
    let external = repository(&root.join("outside"));
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.own_node = Arc::new(hide_node::Local::new(Some(root)));
    runtime.test_dirs.push(state);
    runtime.test_make_bot("b3", "Reports");
    let plan = |path: &str| {
        json!({"op":"plan","plan":{
            "repos":{"selected":{"path":path}},
            "nodes":[{"key":"fix","title":"Fix","kind":"change","delivery":"direct",
                      "repos":["selected"],"criteria":["Fixed"]}]
        }})
    };
    command(
        &mut runtime,
        "sender",
        json!({"op":"create","title":"Pane"}),
    )
    .unwrap();
    let error = command(&mut runtime, "sender", plan(&other)).unwrap_err();
    assert_eq!(code(&error), "mission_repo_unknown");
    assert!(error.contains("inside Hide Bot"));
    thread_seat(&mut runtime);
    runtime.test_bot_project(None);
    by_thread(&mut runtime, json!({"op":"create","title":"Thread"})).unwrap();
    let error = by_thread(&mut runtime, plan(&other)).unwrap_err();
    assert_eq!(code(&error), "mission_repo_unknown");
    assert!(error.contains("inside Hide Bot"));
    by_thread(&mut runtime, plan(&external)).unwrap();
    by_thread(&mut runtime, json!({"op":"start"})).unwrap();
    let actor = &runtime
        .missions
        .book
        .get("mission-2")
        .unwrap()
        .conductor
        .actor;
    let refused = runtime
        .mission_spawn_admission_in(actor, None, "mission-2:fix", true, Some(&other))
        .unwrap_err();
    assert_eq!(code(&refused), "mission_repo_unknown");
    let mut worker = spawn(None, "mission-2:fix", Some("Fix it."));
    if let crate::delivery::Command::Agents {
        command: crate::coordination::Command::Spawn { repo, .. },
    } = &mut worker
    {
        *repo = None;
    }
    let node = crate::node::TEST_NODE;
    let prepared = runtime
        .prepare_delivery(
            node,
            &test_desk_caller(),
            &crate::desk::desk_context(node),
            None,
            worker,
        )
        .unwrap();
    assert_eq!(
        prepared.spawn_place(),
        Some((external.as_str(), Some("cause")))
    );
}

/// A projectless thread works in its own seat folder with no project
/// registration. The first worker can use it even before any pane exists.
#[test]
fn a_projectless_thread_starts_a_plain_folder_mission_in_its_bot_folder() {
    for (bot, relative) in [(None, "work"), (Some("b3"), "bots/b3")] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        runtime.test_dirs.push(scratch_dir("bot-mission"));
        runtime.test_make_bot("b3", "Reports");
        thread_seat_for(&mut runtime, bot);
        runtime.test_bot_project(None);
        let path = runtime.test_dirs[0].path().join("desk").join(relative);
        let expected = hide_platform::path::to_wire(&path).unwrap();
        let create = json!({"op":"create", "title":"Report"});
        runtime.snapshot.git_worktrees_loading = true;
        assert_eq!(
            by_thread(&mut runtime, create.clone()).unwrap_err(),
            "mission_projects_loading"
        );
        runtime.snapshot.git_worktrees_loading = false;
        by_thread(&mut runtime, create).unwrap();
        let mission = runtime.missions.book.get("mission-1").unwrap();
        assert!(mission.plain_folder);
        assert_eq!(mission.bot_folder.as_deref(), Some(bot.unwrap_or("hide")));
        assert_eq!(mission.project, expected);
        assert_eq!(mission.checkout_path, expected);
        assert_eq!(mission.blueprint.destination, None);
        assert!(!runtime.catalog_workspaces().any(|row| row.path == expected));
        let refused = by_thread(
            &mut runtime,
            json!({"op":"plan","plan":{"nodes":[{
                "key":"fix","title":"Fix","kind":"change","delivery":"direct","criteria":["Fixed"]
            }]}}),
        )
        .unwrap_err();
        assert_eq!(code(&refused), "mission_needs_git");
        by_thread(
            &mut runtime,
            json!({"op":"plan","plan":{"nodes":[{
                "key":"notes","title":"Notes","kind":"general","criteria":["Report saved"]
            }]}}),
        )
        .unwrap();
        by_thread(&mut runtime, json!({"op":"start"})).unwrap();
        let mut command = spawn(None, "mission-1:notes", Some("Write the report."));
        if let crate::delivery::Command::Agents {
            command: crate::coordination::Command::Spawn { repo, branch, .. },
        } = &mut command
        {
            *repo = None;
            *branch = None;
        }
        let node = crate::node::TEST_NODE;
        let prepared = runtime
            .prepare_delivery(
                node,
                &test_desk_caller(),
                &crate::desk::desk_context(node),
                None,
                command,
            )
            .unwrap();
        assert_eq!(prepared.spawn_place(), Some((expected.as_str(), None)));
        // An older build wrote the record back without its owner. The
        // original seat can still start work, and no other seat can.
        runtime
            .missions
            .book
            .get_mut("mission-1")
            .unwrap()
            .bot_folder = None;
        let mission = runtime.missions.book.get("mission-1").unwrap();
        assert!(runtime.desk_mission_uses_bot_folder(mission));
        assert!(
            runtime
                .desk_worker_folder(&mission.conductor.actor, None, Some(&expected))
                .unwrap()
                .is_some()
        );
        if let Some(bot) = bot {
            runtime.test_bot_leaving(bot);
            let actor = &runtime
                .missions
                .book
                .get("mission-1")
                .unwrap()
                .conductor
                .actor;
            assert_eq!(
                runtime
                    .desk_worker_folder(actor, None, Some(&expected))
                    .unwrap_err(),
                "spawn_bot_folder_unavailable"
            );
        }
    }
}

/// D-21, B3: a thread conducts one open mission, one waiting for its merges
/// too: its second create is refused naming the open one, which stays.
#[test]
fn a_thread_waiting_for_its_merges_makes_no_second_mission() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    thread_seat(&mut runtime);
    by_thread(
        &mut runtime,
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    runtime
        .missions
        .book
        .missions
        .iter_mut()
        .for_each(|mission| mission.status = MissionStatus::MergeWait);
    assert_eq!(
        by_thread(
            &mut runtime,
            json!({"op": "create", "title": "The next one"})
        )
        .unwrap_err(),
        crate::coordination::refusal("mission_already_conducting", "mission-1 (merge_wait)")
    );
    let missions = &runtime.missions.book.missions;
    assert_eq!(missions.len(), 1);
    assert_eq!(
        (missions[0].title(), missions[0].status),
        ("Fix the bug", MissionStatus::MergeWait)
    );
}

/// B23: a seat's credential commands only the mission its own thread
/// conducts: once the seat speaks for another thread, the mission is not
/// its (`mission_not_conductor`), taking one over is a pane agent's
/// (`access_needs_agent`), and a released seat is refused
/// `desk_not_running`; the mission stays as it was.
#[test]
fn a_seat_commands_only_its_own_threads_mission_while_it_runs() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let thread = thread_seat(&mut runtime);
    by_thread(
        &mut runtime,
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let other = runtime.test_new_thread();
    runtime.test_desk_seat_thread(other);
    for command in [
        json!({"op": "plan", "mission": "mission-1", "plan": criteria_plan()["plan"]}),
        json!({"op": "start", "mission": "mission-1"}),
        json!({"op": "close", "mission": "mission-1", "end": "cancelled", "report": "not mine"}),
    ] {
        assert_eq!(
            by_thread(&mut runtime, command.clone()).unwrap_err(),
            "mission_not_conductor",
            "{command}"
        );
    }
    assert_eq!(
        by_thread(&mut runtime, json!({"op": "take", "mission": "mission-1"})).unwrap_err(),
        crate::access::NEEDS_AGENT
    );
    runtime.test_desk_seat_thread(thread);
    runtime.test_desk_release();
    assert_eq!(
        by_thread(&mut runtime, criteria_plan()).unwrap_err(),
        "desk_not_running"
    );
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_eq!(
        (mission.status, mission.nodes.len()),
        (MissionStatus::Planning, 0)
    );
}

/// D-09, B19, B20, B22: what the operator answers is never the thread's. Its
/// `gate --pass` or `--fix` is refused `mission_gate_operator_only` and the
/// gate stays open; its `decide --clear` takes the question back as
/// withdrawn, with no answer recorded and no decision kept, so a skip of the
/// failed CI on that question is refused.
#[test]
fn a_threads_gate_and_clear_are_never_the_operators_answer() {
    use crate::mission_criteria::{CriterionKind, CriterionState};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    thread_seat(&mut runtime);
    by_thread(
        &mut runtime,
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    by_thread(
        &mut runtime,
        two_gates(json!("the parser on a v1 file"), Value::Null),
    )
    .unwrap();
    by_thread(&mut runtime, json!({"op": "start"})).unwrap();
    checkout_at(&mut runtime, HEAD);
    by_thread(
        &mut runtime,
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-2", "pr": 7}}),
    )
    .unwrap();
    ci_read(&mut runtime, PullRequestChecks::Failed, &["verify"]);
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Fail);

    for pass in [true, false] {
        let refused = by_thread(
            &mut runtime,
            json!({"op": "gate", "node": "fix", "pass": pass, "said": "looks fine"}),
        )
        .unwrap_err();
        assert_eq!(code(&refused), "mission_gate_operator_only");
    }
    let gate = |runtime: &Runtime| {
        let mission = runtime.missions.book.get("mission-1").unwrap();
        mission.nodes[0]
            .criteria
            .iter()
            .find(|line| line.kind == CriterionKind::Human)
            .map(|line| (line.state, line.evidence.clone()))
    };
    assert_eq!(gate(&runtime), Some((CriterionState::Open, None)));

    by_thread(
        &mut runtime,
        json!({"op": "decide", "line": "Skip the failing verify job?", "node": "fix"}),
    )
    .unwrap();
    let key = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .key;
    by_thread(&mut runtime, json!({"op": "decide", "line": null})).unwrap();
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(mission.question.is_none() && mission.decided.is_empty());
    // Kept as an `answered` event with no source: no one answered. Review
    // round 2, S7: every field of it is one an older build has, so a build
    // that writes the history again keeps the mark.
    let last = runtime.missions.events["mission-1"]
        .events
        .last()
        .cloned()
        .unwrap();
    assert_eq!(
        (last.kind, last.source),
        (crate::mission_events::EventKind::Answered, None)
    );
    assert_eq!(
        serde_json::to_value(&last).unwrap(),
        json!({"at_unix_ms": last.at_unix_ms, "kind": "answered", "node": "fix"})
    );
    let refused = by_thread(
        &mut runtime,
        json!({"op": "skip", "node": "fix", "line": "ci", "reason": "the operator said so", "decision": key}),
    )
    .unwrap_err();
    assert_eq!(code(&refused), "mission_criteria_protected");
    assert_eq!(line_state(&runtime, "ci"), CriterionState::Fail);
    assert_eq!(gate(&runtime), Some((CriterionState::Open, None)));
}

/// PRD mission-map-git-criteria B12, beside D-09: a pane Conductor's clear
/// says the operator answered in its pane, so the map says answered and the
/// decision a skip of the node's failed CI rests on is kept, as it was; only a
/// thread's clear withdraws.
#[test]
fn a_pane_conductors_clear_keeps_the_decision_a_skip_rests_on() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    running_criteria_mission(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": "Skip the failing verify job?", "node": "fix"}),
    )
    .unwrap();
    let key = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .key;
    command(
        &mut runtime,
        "sender",
        json!({"op": "decide", "line": null}),
    )
    .unwrap();
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert_eq!(
        mission
            .decided
            .iter()
            .map(|decided| (decided.key, decided.node.as_str()))
            .collect::<Vec<_>>(),
        [(key, "fix")]
    );
    let last = runtime.missions.events["mission-1"]
        .events
        .last()
        .cloned()
        .unwrap();
    assert_eq!(
        (last.kind, last.source),
        (
            crate::mission_events::EventKind::Answered,
            Some(crate::mission_events::AnswerSource::Conversation)
        )
    );
}

/// D-11, B24: a session a thread started under itself neither makes nor
/// takes a mission, and the answer names the thread that conducts; a
/// session no thread started makes one as before.
#[test]
fn a_session_a_thread_started_neither_makes_nor_takes_a_mission() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let thread = thread_seat(&mut runtime);
    rows_owned(
        &mut runtime,
        &[
            ("sender", None),
            ("recipient", Some(crate::model::BotOwner::kept(thread))),
        ],
    );
    let named = format!("hide:thread:{thread}");
    assert_eq!(
        command(
            &mut runtime,
            "recipient",
            json!({"op": "create", "title": "Fix the bug"})
        )
        .unwrap_err(),
        crate::coordination::refusal("mission_thread_session", &named)
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    assert_eq!(
        command(
            &mut runtime,
            "recipient",
            json!({"op": "take", "mission": "mission-1"})
        )
        .unwrap_err(),
        crate::coordination::refusal("mission_thread_session", &named)
    );
    assert_eq!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .conductor
            .actor
            .pane_id,
        "sender"
    );
}

/// Review round 1, S4 (D-20): a mission made during the turn that opened the
/// thread's session, before the thread's line keeps that session, records
/// the session and the profile the seat's process runs, not the line's.
#[test]
fn a_mission_made_in_the_first_turn_records_the_session_its_seat_runs() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let thread = thread_seat(&mut runtime);
    runtime.test_thread_session(thread, None);
    runtime.test_desk_seat_session(crate::desk::AdapterId::CLAUDE, "opened-session", None);
    by_thread(
        &mut runtime,
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let conductor = &runtime.missions.book.get("mission-1").unwrap().conductor;
    assert_eq!(
        conductor
            .session
            .as_ref()
            .map(|session| session.session_id.as_str()),
        Some("opened-session")
    );
}

/// Review rounds 2 and 3, S4 (D-20): a create the seat's process sent before
/// its session opened (it acts from its bind) records no session, never the
/// line's, which may not resume; the session the seat opens fills it once it
/// does, the new session of a later seat whose resume failed replaces it,
/// and so does one opened in the old profile after a switch, which the turn
/// under way runs in. Another thread's open moves nothing.
#[test]
fn a_thread_conductors_record_follows_the_session_its_seat_opens() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let thread = thread_seat(&mut runtime);
    runtime.test_desk_seat_bound();
    by_thread(
        &mut runtime,
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let session = |runtime: &Runtime| {
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .conductor
            .session
            .as_ref()
            .map(|session| (session.agent.clone(), session.session_id.clone()))
    };
    assert_eq!(session(&runtime), None);
    runtime.test_desk_seat_opened("opened-session", false);
    assert_eq!(
        session(&runtime),
        Some(("claude".to_owned(), "opened-session".to_owned()))
    );
    runtime.test_desk_seat_opened("fresh-session", true);
    assert_eq!(
        session(&runtime),
        Some(("claude".to_owned(), "fresh-session".to_owned()))
    );

    // Switched to another profile while the seat opened: the turn runs in
    // the old profile's session, which the record names.
    runtime.test_thread_profile(thread, Some("p-work"));
    runtime.test_desk_seat_opened("old-profile-session", false);
    assert_eq!(
        session(&runtime),
        Some(("claude".to_owned(), "old-profile-session".to_owned()))
    );
    let conductor = &runtime.missions.book.get("mission-1").unwrap().conductor;
    assert_eq!(
        (conductor.profile.as_ref(), conductor.profile_unknown),
        (None, false)
    );

    // The seat taken by another thread opens its session: this mission keeps
    // the one its own thread runs.
    let other = runtime.test_bot_thread(None, "other-session", &[], 2, 0);
    runtime.test_desk_seat_thread(other);
    runtime.test_desk_seat_opened("other-line-session", false);
    assert_eq!(
        session(&runtime),
        Some(("claude".to_owned(), "old-profile-session".to_owned()))
    );
}

/// Mission-163, C1, C2: another agent chosen for a thread that conducts
/// makes no new Conductor: the thread stays the one identity, its record
/// keeps the session that runs while the choice waits, and follows the new
/// agent's session only once that opened, when the thread moves to it.
#[test]
fn a_thread_conductor_follows_another_agent_only_once_its_session_opened() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let thread = thread_seat(&mut runtime);
    runtime.test_desk_seat_bound();
    by_thread(
        &mut runtime,
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    let record = |runtime: &Runtime| {
        let conductor = &runtime.missions.book.get("mission-1").unwrap().conductor;
        (
            conductor.actor.clone(),
            conductor
                .session
                .as_ref()
                .map(|session| (session.agent.clone(), session.session_id.clone())),
        )
    };
    runtime.test_desk_seat_opened("opened-session", false);
    let (actor, _) = record(&runtime);
    runtime.test_thread_switch(thread, crate::desk::AdapterId::PI);
    assert_eq!(
        record(&runtime),
        (
            actor.clone(),
            Some(("claude".to_owned(), "opened-session".to_owned()))
        ),
        "a choice that waits moves nothing"
    );
    assert_eq!(
        runtime.test_thread_agent(thread),
        (Some(crate::desk::AdapterId::CLAUDE), true)
    );
    // An open of the chosen agent that failed moves nothing either.
    runtime.test_switch_failed(thread, crate::desk::AdapterId::PI);
    assert_eq!(
        record(&runtime),
        (
            actor.clone(),
            Some(("claude".to_owned(), "opened-session".to_owned()))
        ),
        "a failed open keeps the old Conductor session"
    );
    assert_eq!(
        runtime.test_thread_agent(thread),
        (Some(crate::desk::AdapterId::CLAUDE), false)
    );
    runtime.test_thread_switch(thread, crate::desk::AdapterId::PI);
    runtime.test_desk_seat_opened_as(crate::desk::AdapterId::PI, "pi-session", false);
    assert_eq!(
        record(&runtime),
        (actor, Some(("pi".to_owned(), "pi-session".to_owned())))
    );
    assert_eq!(
        runtime.test_thread_agent(thread),
        (Some(crate::desk::AdapterId::PI), false)
    );
}

/// Review round 1, S2 (B23): a seat's thread commands only the mission it
/// conducts, even where another mission bound its registration as a node's
/// worker: that node's fields and lines stay that mission's Conductor's and
/// its pane workers'.
#[test]
fn a_seat_commands_no_node_of_another_mission_it_was_bound_to() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    thread_seat(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    command(&mut runtime, "sender", criteria_plan()).unwrap();
    command(&mut runtime, "sender", json!({"op": "start"})).unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op": "node", "node": "fix", "patch": {"status": "working", "agent_id": "agent-9"}}),
    )
    .unwrap();
    for command in [
        json!({"op": "node", "mission": "mission-1", "node": "fix", "patch": {"line": "mine"}}),
        json!({"op": "node", "node": "fix", "patch": {"line": "mine"}}),
        json!({"op": "record", "mission": "mission-1", "node": "fix", "line": "c1", "pass": true, "evidence": "it ran"}),
    ] {
        let refused = by_thread(&mut runtime, command.clone()).unwrap_err();
        assert!(
            ["mission_not_conductor", "mission_none"].contains(&code(&refused)),
            "{command}: {refused}"
        );
    }
    // Review round 2, S2: with a mission of its own that is done, a command
    // naming none means that one and is refused as closed; it never falls
    // through to the open mission its registration works in.
    by_thread(&mut runtime, json!({"op": "create", "title": "Its own"})).unwrap();
    runtime.missions.book.get_mut("mission-2").unwrap().status = MissionStatus::Done;
    for command in [
        json!({"op": "node", "node": "fix", "patch": {"line": "mine"}}),
        json!({"op": "record", "node": "fix", "line": "c1", "pass": true, "evidence": "it ran"}),
    ] {
        let refused = by_thread(&mut runtime, command.clone()).unwrap_err();
        assert_eq!(code(&refused), "mission_closed", "{command}: {refused}");
    }
    let fix = node_view(&runtime, "fix");
    assert_eq!(fix.line, None);
    assert_eq!(
        line_state(&runtime, "c1"),
        crate::mission_criteria::CriterionState::Open
    );
}

/// Review round 1, S5 (D-11, B24): the refusal reads the row's owner the
/// core lays once: a session below one the thread started, kept by the
/// thread, makes no mission. A session with no parent may create one.
#[test]
fn a_session_the_thread_keeps_by_its_row_makes_no_mission() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let thread = thread_seat(&mut runtime);
    rows_owned(
        &mut runtime,
        &[
            ("reviewer", Some(crate::model::BotOwner::kept(thread))),
            ("sender", None),
        ],
    );
    assert_eq!(
        command(
            &mut runtime,
            "reviewer",
            json!({"op": "create", "title": "Fix the bug"})
        )
        .unwrap_err(),
        crate::coordination::refusal("mission_thread_session", &format!("hide:thread:{thread}"))
    );
    command(
        &mut runtime,
        "sender",
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
}

/// Review round 1, S8: a thread Conductor's own check of a node no worker
/// ever had is recorded in the folder its mission works in; it has no pane.
#[test]
fn a_thread_records_its_own_check_in_its_missions_folder() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    thread_seat(&mut runtime);
    by_thread(
        &mut runtime,
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    by_thread(&mut runtime, criteria_plan()).unwrap();
    by_thread(&mut runtime, json!({"op": "start"})).unwrap();
    checkout_at(&mut runtime, HEAD);
    by_thread(
        &mut runtime,
        json!({"op": "record", "node": "fix", "line": "check", "pass": true, "evidence": "cargo test passed", "commit": HEAD}),
    )
    .unwrap();
    assert_eq!(
        line_state(&runtime, "check"),
        crate::mission_criteria::CriterionState::Pass
    );
}

/// PRD bot-thread-conductor D-07, D-15, B4, B17 (c1): the mission screens'
/// Conductor of a thread's mission names the thread a press goes to, which
/// takes the operator's answer, and that answer carries no delivery state;
/// no row names a thread to open in its own place any more.
#[test]
fn a_thread_conductors_view_names_its_thread_and_its_answer_has_no_delivery_state() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let thread = thread_seat(&mut runtime);
    by_thread(
        &mut runtime,
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    by_thread(&mut runtime, criteria_plan()).unwrap();
    by_thread(
        &mut runtime,
        json!({"op": "decide", "line": "Which base?", "options": ["main", "next"]}),
    )
    .unwrap();
    assert_eq!(
        runtime.answer_mission("mission-1", 1, Some(1), None, false),
        Ok(true)
    );
    assert!(
        runtime.mission_answers_due().is_empty(),
        "a thread's answer never goes to the doorbell"
    );
    let view = serde_json::to_value(runtime.mission_view_of("mission-1").unwrap()).unwrap();
    assert_eq!(view["conductor"]["thread"], json!({"thread": thread}));
    assert_eq!(view["conductor"]["takes_answers"], true);
    assert_eq!(
        view["answer"],
        json!({"key": 1, "text": "main", "option": 1}),
        "no delivery state, nothing to send again"
    );

    rows_owned(
        &mut runtime,
        &[("w1:p9", Some(crate::model::BotOwner::kept(thread)))],
    );
    let row = serde_json::to_value(&runtime.snapshot.navigator.agents[0]).unwrap();
    assert!(row.get("bot_owner").is_some() && row.get("opens").is_none());
}

#[test]
fn deleting_the_conducting_thread_leaves_the_mission_running_without_a_destination() {
    let fixture = conducting();
    let desk = crate::desk::restore(fixture._root.path());
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.install_desk_store(desk);
    let thread = thread_seat(&mut runtime);
    by_thread(
        &mut runtime,
        json!({"op": "create", "title": "Fix the bug"}),
    )
    .unwrap();
    by_thread(&mut runtime, criteria_plan()).unwrap();
    by_thread(&mut runtime, json!({"op": "start"})).unwrap();
    let before = runtime.mission_view_of("mission-1").unwrap();
    assert!(before.conductor.present);
    assert_eq!(before.conductor.thread.unwrap().thread, thread);

    let delete = serde_json::from_value(json!({"delete": {"thread": thread}})).unwrap();
    runtime
        .desk_thread_call(delete, crate::product_analytics::ActiveSurface::Desktop)
        .unwrap();
    let after = runtime.mission_view_of("mission-1").unwrap();
    assert_eq!(after.status, MissionStatus::Running);
    assert!(!after.conductor.present);
    assert_eq!(after.conductor.thread, None);
}

#[test]
fn binding_a_worker_does_not_reparent_it_or_grant_the_thread_input() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    thread_seat(&mut runtime);
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    let outside = ledger
        .agents
        .iter_mut()
        .find(|a| a.id == "agent-2")
        .unwrap();
    outside.parent = Some("agent-1".into());
    runtime.hide_started = crate::coordination::started::hide_started(&ledger);
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    by_thread(
        &mut runtime,
        json!({"op":"create","title":"Test an outside registration"}),
    )
    .unwrap();
    by_thread(&mut runtime, criteria_plan()).unwrap();
    by_thread(&mut runtime, json!({"op":"start"})).unwrap();
    by_thread(
        &mut runtime,
        json!({"op":"node","node":"fix","patch":{"status":"working","agent_id":"agent-2"}}),
    )
    .unwrap();
    let ledger = runtime.delivery_state().unwrap();
    assert_eq!(
        ledger
            .agents
            .iter()
            .find(|a| a.id == "agent-2")
            .unwrap()
            .parent
            .as_deref(),
        Some("agent-1")
    );
    assert!(
        !runtime
            .bot_work_kept()
            .iter()
            .any(|w| w.agent_id.as_deref() == Some("agent-2"))
    );
}

#[test]
fn a_resting_thread_raises_one_card_after_twenty_minutes_without_a_parent() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    net_standing(&mut runtime, Starter::Operator);
    runtime.open_test_desk();
    let thread = runtime.test_thread();
    let m = runtime.missions.book.get_mut("mission-1").unwrap();
    m.conductor.actor = Actor::desk_thread(thread, crate::node::TEST_NODE);
    m.conductor.agent_id = None;
    let now = crate::runtime::unix_milliseconds();
    runtime.drive_mission_health(now);
    rested_minutes_ago(&mut runtime, 19);
    assert!(net_view(&runtime).is_none());
    rested_minutes_ago(&mut runtime, 21);
    runtime.drive_safety_net_parents(now);
    assert!(net_parent(&runtime).is_none());
    let card = net_view(&runtime).expect("the operator's card");
    assert!(card.parent_told.is_none());
    assert!(net_asks(&runtime));
}

#[test]
fn an_older_threads_conductor_still_gets_its_question_resend_and_parent_letter_on_both_starts() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    net_standing(&mut runtime, Starter::Thread);
    let now = crate::runtime::unix_milliseconds();
    assert!(runtime.drive_safety_net_parents(now));
    let told = net_parent(&runtime).unwrap();
    assert_eq!(told.letter, crate::missions::NetLetter::Owed);
    let thread = told.thread.unwrap();
    runtime.test_thread_mission(thread, "mission-1");
    runtime
        .decide_mission(
            "mission-1",
            Some("Which base?".into()),
            (None, vec![], None, None, vec![]),
            None,
            now,
        )
        .unwrap();
    let key = runtime.missions.book.missions[0]
        .question
        .as_ref()
        .unwrap()
        .key;
    assert_eq!(
        runtime.answer_mission("mission-1", key, None, Some("Use main".into()), false),
        Ok(true)
    );
    runtime.missions.book.missions[0]
        .answer
        .as_mut()
        .unwrap()
        .unconfirmed = true;
    for _ in 0..2 {
        net_restart(&mut runtime);
        runtime.snapshot_delta_payload(0);
        let mission = &runtime.missions.book.missions[0];
        assert_eq!(mission.decision.as_deref(), Some("Which base?"));
        assert!(mission.answer.as_ref().unwrap().unconfirmed);
        assert_eq!(net_parent(&runtime).as_ref(), Some(&told));
        assert!(
            runtime
                .mission_view_of("mission-1")
                .unwrap()
                .conductor
                .thread
                .is_none()
        );
        assert!(runtime.test_seat_turn().is_none());
        assert!(runtime.mission_answers_due().is_empty());
    }
    assert_eq!(
        runtime.answer_mission("mission-1", key, None, None, true),
        Ok(true)
    );
    assert_eq!(runtime.mission_answers_due().len(), 1);
    assert!(runtime.settle_net_letter("mission-1", now, Ok("letter-7".into()), now));
    assert!(matches!(
        net_parent(&runtime).unwrap().letter,
        crate::missions::NetLetter::Sent { .. }
    ));
}

#[test]
fn a_merge_wait_transition_marks_the_thread_once_even_if_a_report_follows() {
    for by in ["hide", "conductor"] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        for step in [
            json!({"op":"create","title":"Stack"}),
            json!({"op":"plan","plan":{"nodes":[{"key":"api","title":"API","kind":"change","criteria":["it works"],"delivery":"pr"}]}}),
            json!({"op":"start"}),
        ] {
            command(&mut runtime, "sender", step).unwrap();
        }
        without_gate(&mut runtime);
        command(
            &mut runtime,
            "sender",
            json!({"op":"node","node":"api","patch":{"pr":7,"status":"done"}}),
        )
        .unwrap();
        runtime.note_mission_pulls(
            crate::node::TEST_NODE,
            &github(vec![pull(7, "a1", PullRequestBadge::Open, None)], false),
        );
        runtime.open_test_desk();
        let thread = runtime.test_thread();
        runtime.test_thread_mission(thread, "mission-1");
        let mission = runtime.missions.book.get_mut("mission-1").unwrap();
        mission.conductor.actor = Actor::desk_thread(thread, crate::node::TEST_NODE);
        mission.conductor.agent_id = None;
        let now = crate::runtime::unix_milliseconds();
        mission.wakes.clear();
        if by == "hide" {
            runtime.tick_desk_mission_inputs();
            assert!(runtime.hide_close("mission-1", now));
            runtime.save_missions();
            // No client pulls a snapshot. The local coordinator alone
            // has to wake the closed seat, just once.
            assert!(runtime.tick_desk_mission_inputs());
            assert!(!runtime.tick_desk_mission_inputs());
            let text = runtime
                .test_thread_input(thread)
                .expect("Hide's close wakes the thread");
            assert!(text.contains("Hide closed mission mission-1"), "{text}");
        } else {
            runtime
                .close_mission(
                    "mission-1",
                    crate::missions::MissionEnd::MergeWait,
                    None,
                    by,
                    now,
                )
                .unwrap();
            assert!(
                runtime.test_thread_input(thread).is_none(),
                "its own close needs no turn"
            );
        }
        runtime.snapshot_delta_payload(0);
        assert_eq!(
            runtime.missions.book.missions[0].status,
            crate::missions::MissionStatus::MergeWait
        );
        assert!(runtime.test_thread_unread(thread));
        assert!(
            runtime.desk_event(
                crate::runtime::desk::DeskEvent::decode(
                    "desk_thread_seen",
                    json!({"thread":thread,"through":1})
                )
                .unwrap()
            )
        );
        runtime
            .close_mission(
                "mission-1",
                crate::missions::MissionEnd::MergeWait,
                Some("Merge #7".into()),
                "conductor",
                now + 1,
            )
            .unwrap();
        runtime.snapshot_delta_payload(0);
        assert!(!runtime.test_thread_unread(thread));
    }
}

#[test]
fn a_gate_choice_reaches_the_thread_without_passing_the_gate_twice() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let key = reached_gate(&mut runtime);
    let number = thread_seat(&mut runtime);
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission.conductor.actor = Actor::desk_thread(number, crate::node::TEST_NODE);
    mission.conductor.agent_id = Some("agent-9".into());
    assert_eq!(
        runtime.answer_mission("mission-1", key, Some(1), None, false),
        Ok(true)
    );
    let saved =
        crate::missions::encode_mission(runtime.missions.book.get("mission-1").unwrap()).unwrap();
    runtime.missions.book = crate::missions::decode(&saved).unwrap().book;
    let mission = runtime.missions.book.get("mission-1").unwrap();
    assert!(mission.question.is_none());
    assert_eq!(mission.turn_answers.len(), 1);
    assert_eq!(mission.turn_answers[0].answer.text, "Go on");
    assert!(runtime.mission_answers_due().is_empty());
    let count = runtime.missions.events["mission-1"].events.len();
    runtime.mission_answer_taken("mission-1", key, number);
    runtime.mission_answer_taken("mission-1", key, number);
    assert!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .turn_answers
            .is_empty()
    );
    assert_eq!(runtime.missions.events["mission-1"].events.len(), count);
}

/// The limit belongs to the thread, including work it still owes from an
/// earlier mission. Seed the earlier book as it would load after restart.
fn pending_in_another_mission(runtime: &mut Runtime, thread: u64, gate: bool) {
    let mut old = crate::missions::tests::planned_mission();
    old.id = "mission-99".into();
    old.status = crate::missions::MissionStatus::Done;
    old.conductor.actor = Actor::desk_thread(thread, crate::node::TEST_NODE);
    old.turn_answers = (1..=32)
        .map(|key| crate::missions::TurnAnswer {
            question: format!("Question {key}"),
            node: None,
            gate,
            answer: crate::missions::Answer {
                key,
                text: format!("Answer {key}"),
                option: None,
                at_unix_ms: key,
                delivered: false,
                unconfirmed: false,
            },
        })
        .collect();
    runtime.missions.book.missions.push(old);
}

#[test]
fn a_full_thread_keeps_its_answers_and_still_accepts_a_gate() {
    for settled in [false, true] {
        let fixture = conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        let key = reached_gate(&mut runtime);
        let number = thread_seat(&mut runtime);
        let mission = runtime.missions.book.get_mut("mission-1").unwrap();
        mission.conductor.actor = Actor::desk_thread(number, crate::node::TEST_NODE);
        mission.conductor.agent_id = Some("agent-9".into());
        pending_in_another_mission(&mut runtime, number, settled);
        assert_eq!(
            runtime.answer_mission("mission-1", key, Some(1), None, false),
            Ok(true)
        );
        let mission = runtime.missions.book.get("mission-1").unwrap();
        assert!(mission.question.is_none());
        assert!(
            mission
                .wakes
                .iter()
                .any(|wake| wake.to.is_none()
                    && wake.event == crate::missions::WakeEvent::GatePassed)
        );
        let old = &runtime
            .missions
            .book
            .get("mission-99")
            .unwrap()
            .turn_answers;
        assert_eq!(old.len() + mission.turn_answers.len(), 32);
        assert_eq!(old[0].answer.key, if settled { 2 } else { 1 });
    }
}

#[test]
fn a_full_thread_refuses_the_next_ordinary_answer_on_the_question_until_there_is_room() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    command(
        &mut runtime,
        "sender",
        json!({"op":"create","title":"Full"}),
    )
    .unwrap();
    let thread = thread_seat(&mut runtime);
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission.conductor.actor = Actor::desk_thread(thread, crate::node::TEST_NODE);
    mission.conductor.agent_id = Some("agent-9".into());
    runtime
        .decide_mission(
            "mission-1",
            Some("Next?".into()),
            (None, vec![], None, None, vec![]),
            None,
            10,
        )
        .unwrap();
    let key = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .key;
    pending_in_another_mission(&mut runtime, thread, false);
    assert!(runtime.mission_answer_event("mission-1", key, None, Some("Go".into()), false));
    let view = runtime.mission_view_of("mission-1").unwrap();
    assert_eq!(
        view.answer_failed,
        Some(crate::missions::AnswerFailure::AnswersPending)
    );
    assert!(view.answer.is_none());
    runtime.mission_answer_taken("mission-99", 1, thread);
    assert_eq!(
        runtime.mission_view_of("mission-1").unwrap().answer_failed,
        None
    );
    assert_eq!(
        runtime.answer_mission("mission-1", key, None, Some("Go".into()), false),
        Ok(true)
    );
}

/// The operator's stop of a mission a thread conducts (hide-private
/// docs/missions.md, Stopping a mission): its running turn stops, what waits
/// for it starts no turn and rides along with none, and the operator's words
/// are the first input of its next one, which lets the rest go once it ended
/// done with nothing asked.
#[test]
fn a_stopped_missions_thread_takes_the_operators_words_before_anything_else() {
    use crate::runtime::mission_halt::{HaltPlan, HaltStageView};
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let thread = thread_seat(&mut runtime);
    for step in [
        json!({"op": "create", "title": "Fix the bug"}),
        criteria_plan(),
        json!({"op": "start"}),
    ] {
        by_thread(&mut runtime, step).unwrap();
    }
    runtime.test_turn_start();
    assert!(runtime.desk_turn_runs(thread));
    assert!(runtime.mission_halt_event("mission-1"));
    let mission = runtime.missions.book.get("mission-1").unwrap();
    let halt = mission.halt.as_ref().unwrap();
    let key = halt.key;
    assert!(halt.agent("agent-9").unwrap().cut, "its turn was stopped");
    runtime.test_turn_end();
    assert!(!runtime.desk_turn_runs(thread));

    let actor = Actor::desk_thread(thread, crate::node::TEST_NODE);
    runtime
        .post_status(
            &actor,
            "child:x".into(),
            "a child is blocked".into(),
            false,
            1,
        )
        .unwrap();
    runtime.tick_desk_mission_inputs();
    assert_eq!(runtime.test_seat_turn(), None, "nothing starts a turn");
    assert_eq!(
        runtime.test_thread_input(thread),
        None,
        "and the operator's own message brings none of it along"
    );

    assert!(runtime.mission_go_on_event("mission-1", key, "Only the token table"));
    let text = runtime
        .test_thread_input(thread)
        .expect("the words are its next turn's input");
    assert!(text.contains("] Only the token table"), "{text}");
    let items = runtime.test_thread_items(thread).unwrap();
    assert_eq!(
        items
            .iter()
            .filter(|item| matches!(
                item,
                crate::model::DeskItem::MissionAnswer { answer, .. }
                    if answer == "Only the token table"
            ))
            .count(),
        1,
        "and one line of its conversation"
    );
    // The turn that took them ends done on a question of its own.
    let now = crate::runtime::memory::now_ms();
    runtime.mission_answer_taken("mission-1", key, thread);
    runtime
        .decide_mission(
            "mission-1",
            Some("Drop the mail template too?".into()),
            (None, vec![], None, None, vec![]),
            None,
            now,
        )
        .unwrap();
    runtime.drive_mission_halts(now);
    let stage = |runtime: &Runtime| {
        runtime
            .mission_view_of("mission-1")
            .unwrap()
            .halt
            .map(|halt| halt.stage)
    };
    assert_eq!(
        stage(&runtime),
        Some(HaltStageView::Planning {
            waits_on: HaltPlan::Question
        })
    );
    let question = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .key;
    assert_eq!(
        runtime.answer_mission("mission-1", question, None, Some("Yes".into()), false),
        Ok(true)
    );
    runtime.drive_mission_halts(now);
    assert!(stage(&runtime).is_some(), "the answer is still to be read");
    runtime.mission_answer_taken("mission-1", question, thread);
    runtime.drive_mission_halts(now);
    assert_eq!(stage(&runtime), None, "the plan is changed: the rest go on");
}

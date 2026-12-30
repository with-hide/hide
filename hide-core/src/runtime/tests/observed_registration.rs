//! An agent observed in a pane with a confirmed session registers once as an
//! unnamed operator root, on this machine and on a connected device alike,
//! without waiting for prior collaboration (with-hide/hide#4195).

use super::core_letters::Pair;
use super::*;
use crate::coordination::{AgentRecord, Command as AgentCommand, identity_wait};
use crate::delivery::worker::Worker;
use crate::delivery::{Actor, Command};
use crate::handle::ChangeNotifier;
use crate::runtime::delivery::tests::{authority, fixture, set_live};
use serde_json::{Value, json};

const WITHIN: Duration = Duration::from_secs(5);

fn agent_entry(pane: &str, name: Option<&str>, kind: &str, session: Option<&str>) -> Value {
    let mut agent = json!({
        "id": name.unwrap_or(pane),
        "pane_id": pane,
        "agent": kind,
        "agent_status": "idle",
        "state_change_seq": 1,
    });
    if let Some(name) = name {
        agent["name"] = json!(name);
    }
    if let Some(value) = session {
        agent["agent_session"] = json!({
            "kind": "id",
            "value": value,
        });
        agent["lineage_session"] = json!(crate::engine::tokens::session_digest(value));
    }
    agent
}

fn pane_entry(pane: &str) -> Value {
    json!({
        "pane_id": pane,
        "workspace_id": "workspace",
        "tab_id": "tab",
        "terminal_id": format!("terminal-{pane}"),
        "cwd": "/checkouts/fixture",
    })
}

fn observed_payload(agents: Vec<Value>, panes: Vec<Value>) -> SessionSnapshotPayload {
    serde_json::from_value(json!({
        "panes": panes,
        "agents": agents,
    }))
    .unwrap()
}

fn run_command(
    runtime: &Arc<Mutex<Runtime>>,
    device: &str,
    caller: &str,
    command: Command,
) -> Result<Value, String> {
    let prepared = {
        let mut guard = runtime.lock().unwrap();
        let context = guard
            .workspace_control_query(device, caller, crate::workspace_control::Query::Info)
            .map(|info| info.context)
            .unwrap_or_else(|_| {
                authority(&Actor {
                    pane_id: caller.into(),
                    name: caller.into(),
                    kind: "codex".into(),
                    device_id: device.into(),
                    session: None,
                })
                .context
            });
        guard.prepare_delivery(device, caller, &context, None, command)?
    };
    prepared.run(WITHIN)
}

fn add_tab_pane(runtime: &mut Runtime, pane_id: &str) {
    let tab = &mut runtime.snapshot.navigator.workspaces[0].checkouts[0].tabs[0];
    let mut pane = tab.panes[0].clone();
    pane.id = pane_id.into();
    pane.terminal_id = Some(format!("terminal-{pane_id}"));
    tab.panes.push(pane);
}

/// Issue #4195: an agent started from the UI (whose engine name is Hide's
/// synthetic `task_agent_name`) registers as an unnamed root once its session
/// is confirmed, so `hide agent show here`, `hide agent show <pane>` and
/// `hide ps` find it without prior collaboration, with no duplicate on repeat
/// publishes or restart.
#[test]
fn ui_opened_agent_registers_as_unnamed_root_once_session_is_confirmed() {
    let root = tempfile::tempdir().unwrap();
    let (runtime, _, _, path) = fixture(root.path());
    let fake = FakeEngine::start(|method, _| panic!("unexpected engine call: {method}"));
    let scope = fake.scope().to_str().unwrap().to_owned();
    let (worker, client) = Worker::store(
        Arc::downgrade(&runtime),
        ChangeNotifier::noop(),
        path.clone(),
    )
    .unwrap();
    {
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client);
        set_live(&mut guard, Some(&fake));
        add_tab_pane(&mut guard, "w1:p2");
    }

    let made_name = crate::fork::task_agent_name("codex", "w1:p2");
    // Before its first turn, an agent reporting no session yet does not
    // register, and `hide agent show here` stays read-only.
    let resting = observed_payload(
        vec![
            agent_entry("sender", Some("sender"), "codex", Some("sender-native")),
            agent_entry("w1:p2", Some(&made_name), "codex", None),
        ],
        vec![pane_entry("sender"), pane_entry("w1:p2")],
    );
    runtime.lock().unwrap().observe_delivery_laid(
        crate::node::TEST_NODE,
        &resting,
        Some(&scope),
        None,
    );
    assert_eq!(
        run_command(
            &runtime,
            crate::node::TEST_NODE,
            "w1:p2",
            Command::Agents {
                command: AgentCommand::Show { id: "here".into() },
            },
        )
        .unwrap_err(),
        "native_identity_required"
    );

    // Once the session is confirmed, Hide registers it automatically as an
    // unnamed root without any prior letter, spawn or `hide agent register`.
    let active = observed_payload(
        vec![
            agent_entry("sender", Some("sender"), "codex", Some("sender-native")),
            agent_entry("w1:p2", Some(&made_name), "codex", Some("sess-ui-1")),
        ],
        vec![pane_entry("sender"), pane_entry("w1:p2")],
    );
    runtime.lock().unwrap().observe_delivery_laid(
        crate::node::TEST_NODE,
        &active,
        Some(&scope),
        None,
    );

    wait_for("ui-opened agent registration", || {
        let guard = runtime.lock().unwrap();
        guard
            .delivery_state()
            .ok()
            .is_some_and(|ledger| ledger.agents.iter().any(|r| !r.ended && r.pane == "w1:p2"))
    });

    let shown = run_command(
        &runtime,
        crate::node::TEST_NODE,
        "w1:p2",
        Command::Agents {
            command: AgentCommand::Show { id: "here".into() },
        },
    )
    .unwrap();
    let id = shown["id"].as_str().unwrap().to_owned();
    assert_eq!(
        shown["name"], id,
        "unnamed root wire name is its registration id"
    );
    assert!(shown["parent"].is_null());
    assert!(shown["origin"].is_null());
    assert_eq!(shown["pane"], "w1:p2");

    // Looking up by pane id from another pane also succeeds.
    let by_pane = run_command(
        &runtime,
        crate::node::TEST_NODE,
        "sender",
        Command::Agents {
            command: AgentCommand::Show { id: "w1:p2".into() },
        },
    )
    .unwrap();
    assert_eq!(by_pane["id"], id);

    // `hide ps` reports the registration id (never `null`).
    let ps = runtime
        .lock()
        .unwrap()
        .ps_rows(crate::node::TEST_NODE, "w1:p2")
        .unwrap()
        .answer(true);
    assert!(
        ps.panes.iter().any(|pane| pane.pane == "w1:p2"
            && pane.agent.as_ref().and_then(|a| a.id.as_deref()) == Some(id.as_str()))
            || ps
                .agents
                .iter()
                .any(|agent| agent.id.as_deref() == Some(id.as_str())),
        "ps should report registration {id}: {ps:?}"
    );

    // Repeated session publishes create no duplicate registration.
    runtime.lock().unwrap().observe_delivery_laid(
        crate::node::TEST_NODE,
        &active,
        Some(&scope),
        None,
    );
    let ledger = runtime.lock().unwrap().delivery_state().unwrap();
    let matching: Vec<_> = ledger.agents.iter().filter(|r| r.pane == "w1:p2").collect();
    assert_eq!(matching.len(), 1);
    assert!(matching[0].name.is_none());
    assert!(matching[0].parent.is_none());
    assert!(matching[0].origin.is_none());
    assert!(ledger.identity_waits.is_empty());

    // Simulate a daemon restart reading back the saved ledger: observing the
    // restored pane with the same session creates no second registration.
    drop(worker);
    let saved_ledger = crate::delivery::store::load(&path).unwrap();
    let (worker2, client2) =
        Worker::store(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
    {
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client2);
        guard.publish_delivery(Arc::new(saved_ledger), false);
        guard.observe_delivery_laid(crate::node::TEST_NODE, &active, Some(&scope), None);
    }
    let after_restart = run_command(
        &runtime,
        crate::node::TEST_NODE,
        "w1:p2",
        Command::Agents {
            command: AgentCommand::Show { id: "here".into() },
        },
    )
    .unwrap();
    assert_eq!(after_restart["id"], id);
    let ledger_after = runtime.lock().unwrap().delivery_state().unwrap();
    assert_eq!(
        ledger_after
            .agents
            .iter()
            .filter(|r| r.pane == "w1:p2")
            .count(),
        1
    );
    drop(worker2);
}

/// Issue #4195 across two paired cores: an agent opened on the paired desktop
/// registers automatically once its session is confirmed, so the laptop's
/// `hide agent list --device` lists it and a cross-machine letter reaches it
/// with no prior collaboration, while permission grants remain enforced.
#[test]
fn paired_device_opened_agent_appears_in_remote_list_and_respects_grants() {
    let pair = Pair::start();
    let mini_scope = pair
        .mini
        .runtime
        .lock()
        .unwrap()
        .live
        .as_ref()
        .unwrap()
        .socket_path
        .to_str()
        .unwrap()
        .to_owned();
    let made_name = crate::fork::task_agent_name("codex", "w1:p9");
    {
        let mut guard = pair.mini.runtime.lock().unwrap();
        add_tab_pane(&mut guard, "w1:p9");
        let payload = observed_payload(
            vec![agent_entry(
                "w1:p9",
                Some(&made_name),
                "codex",
                Some("sess-mini-ui"),
            )],
            vec![pane_entry("w1:p9")],
        );
        guard.observe_delivery_laid("mac-mini", &payload, Some(&mini_scope), None);
    }

    wait_for("paired desktop observed agent registration", || {
        let guard = pair.mini.runtime.lock().unwrap();
        guard
            .delivery_state()
            .ok()
            .is_some_and(|ledger| ledger.agents.iter().any(|r| !r.ended && r.pane == "w1:p9"))
    });

    // Inside the paired desktop tab, `hide agent show here` succeeds.
    let shown = run_command(
        &pair.mini.runtime,
        "mac-mini",
        "w1:p9",
        Command::Agents {
            command: AgentCommand::Show { id: "here".into() },
        },
    )
    .unwrap();
    let mini_id = shown["id"].as_str().unwrap().to_owned();
    assert_eq!(shown["name"], mini_id);

    // From the laptop, `hide agent list --device mac-mini` lists the agent
    // (and excludes code-owned identities).
    let list = run_command(
        &pair.mac.runtime,
        crate::node::TEST_NODE,
        "worker",
        Command::Agents {
            command: AgentCommand::List {
                live: true,
                machine: Some("mac-mini".into()),
            },
        },
    )
    .unwrap();
    let items = list["items"].as_array().unwrap();
    assert!(
        items.iter().any(|item| item["id"] == mini_id),
        "remote list should include the opened agent {mini_id}: {list}"
    );
    assert!(
        items
            .iter()
            .all(|item| !item["kind"].as_str().is_some_and(|k| k == "hide")),
        "code-owned identities must not leak into remote agent list"
    );

    // And the laptop can send a letter directly to it without prior collaboration.
    let target = format!("core:mac-mini:agent:{mini_id}");
    let sent = run_command(
        &pair.mac.runtime,
        crate::node::TEST_NODE,
        "worker",
        Command::Send {
            target,
            intent: "m174-first-letter".into(),
            body: "hello opened agent".into(),
            kind: "request".into(),
            now: false,
            force: false,
        },
    )
    .unwrap();
    assert!(sent["id"].is_string());

    // Revoking the laptop's grant still refuses remote listing (`machine_not_permitted`).
    pair.paired(false, true, true);
    let refused = run_command(
        &pair.mac.runtime,
        crate::node::TEST_NODE,
        "worker",
        Command::Agents {
            command: AgentCommand::List {
                live: true,
                machine: Some("mac-mini".into()),
            },
        },
    )
    .unwrap_err();
    assert_eq!(refused, "machine_not_permitted");
}

/// Terminal-typed agents (no engine name, immediate session such as Claude Code)
/// register via the exact same path, can later be named in place by
/// `hide agent register --name`, and are never resurrected after
/// `hide agent end --keep-pane`.
#[test]
fn terminal_typed_agent_registers_names_in_place_and_honors_end_keep_pane() {
    let root = tempfile::tempdir().unwrap();
    let (runtime, _, _, path) = fixture(root.path());
    let fake = FakeEngine::start(|method, _| match method {
        "session" => reply(fake::session(json!({
            "agents": [{
                "pane_id": "w1:p5",
                "workspace_id": "workspace",
                "tab_id": "tab",
                "terminal_id": "terminal-w1:p5",
                "revision": 1,
                "focused": false,
                "agent_status": "idle",
                "agent": "claude",
                "agent_session": {
                    "source": "hook:claude",
                    "agent": "claude",
                    "kind": "id",
                    "value": "sess-claude-typed"
                }
            }]
        }))),
        "report_pane_tokens" => reply(()),
        other => panic!("unexpected engine call: {other}"),
    });
    let scope = fake.scope().to_str().unwrap().to_owned();
    let (worker, client) =
        Worker::store(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
    {
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client);
        set_live(&mut guard, Some(&fake));
        add_tab_pane(&mut guard, "w1:p5");
    }

    // Typed directly in terminal: no engine name, immediate session.
    let typed = observed_payload(
        vec![agent_entry(
            "w1:p5",
            None,
            "claude",
            Some("sess-claude-typed"),
        )],
        vec![pane_entry("w1:p5")],
    );
    runtime.lock().unwrap().observe_delivery_laid(
        crate::node::TEST_NODE,
        &typed,
        Some(&scope),
        None,
    );

    wait_for("terminal-typed agent registration", || {
        let guard = runtime.lock().unwrap();
        guard
            .delivery_state()
            .ok()
            .is_some_and(|ledger| ledger.agents.iter().any(|r| !r.ended && r.pane == "w1:p5"))
    });

    let before = run_command(
        &runtime,
        crate::node::TEST_NODE,
        "w1:p5",
        Command::Agents {
            command: AgentCommand::Show { id: "here".into() },
        },
    )
    .unwrap();
    let id = before["id"].as_str().unwrap().to_owned();
    assert_eq!(before["name"], id);

    // Explicit `hide agent register --name` names the unnamed root in place,
    // preserving its registration id without duplication.
    let named = run_command(
        &runtime,
        crate::node::TEST_NODE,
        "w1:p5",
        Command::Agents {
            command: AgentCommand::Register {
                check: false,
                machine: None,
                host_scope: scope.clone(),
                session: "sess-claude-typed".into(),
                instance: "w1:p5".into(),
                name: "custom-root".into(),
                pane: "w1:p5".into(),
                parent: None,
                project: None,
            },
        },
    )
    .unwrap();
    assert_eq!(named["id"], id);
    assert_eq!(named["name"], "custom-root");

    // Trying to rename an already-named registration still fails with `registration_conflict`.
    let conflict = run_command(
        &runtime,
        crate::node::TEST_NODE,
        "w1:p5",
        Command::Agents {
            command: AgentCommand::Register {
                check: false,
                machine: None,
                host_scope: scope.clone(),
                session: "sess-claude-typed".into(),
                instance: "w1:p5".into(),
                name: "other-name".into(),
                pane: "w1:p5".into(),
                parent: None,
                project: None,
            },
        },
    )
    .unwrap_err();
    assert_eq!(conflict, "registration_conflict");

    // Ending with `--keep-pane` leaves the pane running; subsequent publishes
    // must NOT resurrect the ended execution, and `show here` returns `participant_ended`.
    run_command(
        &runtime,
        crate::node::TEST_NODE,
        "w1:p5",
        Command::Agents {
            command: AgentCommand::End {
                id: id.clone(),
                actor: None,
                keep_pane: true,
            },
        },
    )
    .unwrap();
    runtime.lock().unwrap().observe_delivery_laid(
        crate::node::TEST_NODE,
        &typed,
        Some(&scope),
        None,
    );
    let ended = run_command(
        &runtime,
        crate::node::TEST_NODE,
        "w1:p5",
        Command::Agents {
            command: AgentCommand::Show { id: "here".into() },
        },
    )
    .unwrap_err();
    assert_eq!(ended, "participant_ended");
    let ledger = runtime.lock().unwrap().delivery_state().unwrap();
    assert_eq!(
        ledger.agents.iter().filter(|r| r.pane == "w1:p5").count(),
        1
    );
    drop(worker);
}

/// Observed registration yields to spawns (`identity_waits`), in-flight forks
/// (`forks_in_flight`), carried continuations (`rebind`), and pane session
/// replacements (`succeed`) so parent, origin, name, and brief are never overwritten.
#[test]
fn observed_registration_yields_to_spawn_fork_rebind_and_succession() {
    let root = tempfile::tempdir().unwrap();
    let (runtime, _, _, path) = fixture(root.path());
    let fake = FakeEngine::start(|method, _| panic!("unexpected engine call: {method}"));
    let scope = fake.scope().to_str().unwrap().to_owned();
    let (worker, client) =
        Worker::store(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();

    // Seed:
    // 1. A live parent `agent-1` in `w1:p1`
    // 2. A live delegated child `agent-2` in `w1:p2` (will be succeeded by a new session)
    // 3. A sleeping delegated child `agent-3` in `w1:p3-old` (will rebind to `w1:p3-new`)
    // 4. An `IdentityWait` (`Owed::Spawn`) for `w1:p4`
    let make_record =
        |id: &str, pane: &str, sess: &str, name: Option<&str>, parent: Option<&str>| AgentRecord {
            id: id.into(),
            name: name.map(str::to_owned),
            machine: crate::node::TEST_NODE.into(),
            host_scope: scope.clone(),
            native_machine: "fixture-machine".into(),
            session: sess.into(),
            instance: pane.into(),
            pane: pane.into(),
            parent: parent.map(str::to_owned),
            origin: None,
            project: None,
            actor: Actor {
                pane_id: pane.into(),
                name: name.unwrap_or(pane).into(),
                kind: "codex".into(),
                device_id: crate::node::TEST_NODE.into(),
                session: crate::engine::tokens::session_digest(sess),
            },
            ended: false,
            ended_explicitly: false,
            terminal_id: Some(format!("terminal-{pane}")),
            forked: false,
            successor: None,
            end: None,
            said_at: None,
            child_turn: None,
        };
    let child_rebind_from = make_record(
        "agent-3",
        "w1:p3-old",
        "sess-sleep",
        Some("sleeper"),
        Some("agent-1"),
    );
    let mut spawn_record = crate::coordination::room::tests::spawn(4, 1, None);
    spawn_record.name = "spawned-worker".into();
    spawn_record.pane = Some("w1:p4".into());
    spawn_record.path = Some("/checkouts/fixture".into());
    let initial = crate::delivery::ledger::Ledger {
        next_id: 6,
        agents: vec![
            make_record("agent-1", "w1:p1", "sess-parent", Some("lead"), None),
            make_record(
                "agent-2",
                "w1:p2",
                "sess-child-old",
                Some("worker"),
                Some("agent-1"),
            ),
            child_rebind_from.clone(),
        ],
        spawns: vec![spawn_record],
        identity_waits: vec![identity_wait::IdentityWait {
            id: "wait-5".into(),
            machine: crate::node::TEST_NODE.into(),
            pane: "w1:p4".into(),
            name: "spawned-worker".into(),
            kind: "codex".into(),
            owed: identity_wait::Owed::Spawn {
                spawn: "spawn-4".into(),
            },
        }],
        ..Default::default()
    };
    initial.validate().unwrap();
    {
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client.clone());
        set_live(&mut guard, Some(&fake));
        for p in [
            "w1:p1",
            "w1:p2",
            "w1:p3-new",
            "w1:p4",
            "w1:p5-fork",
            "w1:p6-plain",
        ] {
            add_tab_pane(&mut guard, p);
        }
        guard.publish_delivery(Arc::new(initial), false);
        // Mark `w1:p3-new` as a rebind target for sleeping `agent-3`.
        let mut to_actor = child_rebind_from.actor.clone();
        to_actor.pane_id = "w1:p3-new".into();
        guard.registration_rebinds.insert(
            "agent-3".into(),
            crate::coordination::Rebind {
                from: child_rebind_from.actor.clone(),
                to: to_actor,
                pane: "w1:p3-new".into(),
                terminal_id: Some("terminal-w1:p3-new".into()),
                session: None,
            },
        );
        // Mark `w1:p5-fork` as an in-flight fork whose `link_fork` has not run yet.
        let generation = guard.live_generation;
        guard.forks_in_flight.insert(
            "w1:p1".into(),
            crate::runtime::agents::PendingFork {
                generation,
                issued_serial: 0,
                press: 1,
                tab_label: None,
                origin: crate::runtime::events::ForkOrigin::Operator,
                screen: None,
                tab_id: None,
                pane_id: Some("w1:p5-fork".into()),
                focused: None,
                kind: "claude".into(),
                name: "fork-w1-p1-1-1".into(),
                launch: Default::default(),
                profile: None,
            },
        );
    }

    // Observe all six panes at once:
    // - w1:p1: existing parent (no dup)
    // - w1:p2: new session `sess-child-new` (must succeed `agent-2` and inherit `parent: agent-1`)
    // - w1:p3-new: woken `sess-sleep` (must rebind `agent-3`, keeping id/name/parent)
    // - w1:p4: spawned child session `sess-spawn` (must yield to `wait-1`)
    // - w1:p5-fork: fork session `sess-fork` while in-flight (must yield to `forks_in_flight`)
    // - w1:p6-plain: ordinary opened pane `sess-plain` (MUST auto-register as unnamed root!)
    let payload = observed_payload(
        vec![
            agent_entry("w1:p1", Some("lead"), "codex", Some("sess-parent")),
            agent_entry("w1:p2", Some("worker"), "codex", Some("sess-child-new")),
            agent_entry("w1:p3-new", Some("sleeper"), "codex", Some("sess-sleep")),
            agent_entry("w1:p4", Some("spawned-worker"), "codex", Some("sess-spawn")),
            agent_entry(
                "w1:p5-fork",
                Some("fork-w1-p1-1-1"),
                "claude",
                Some("sess-fork"),
            ),
            agent_entry("w1:p6-plain", None, "codex", Some("sess-plain")),
        ],
        vec![
            pane_entry("w1:p1"),
            pane_entry("w1:p2"),
            pane_entry("w1:p3-new"),
            pane_entry("w1:p4"),
            pane_entry("w1:p5-fork"),
            pane_entry("w1:p6-plain"),
        ],
    );
    runtime.lock().unwrap().observe_delivery_laid(
        crate::node::TEST_NODE,
        &payload,
        Some(&scope),
        None,
    );

    wait_for(
        "upkeep settles rebind, succession and plain observed agent",
        || {
            let guard = runtime.lock().unwrap();
            guard.delivery_state().ok().is_some_and(|ledger| {
                ledger
                    .agents
                    .iter()
                    .any(|r| !r.ended && r.pane == "w1:p6-plain")
            })
        },
    );

    let ledger = runtime.lock().unwrap().delivery_state().unwrap();
    // 1. Plain pane registered as unnamed root.
    let plain = ledger
        .agents
        .iter()
        .find(|r| !r.ended && r.pane == "w1:p6-plain")
        .unwrap();
    assert!(plain.name.is_none() && plain.parent.is_none() && plain.origin.is_none());
    // 2. Spawn pane NOT prematurely registered (still owned by `wait-1`).
    assert!(!ledger.agents.iter().any(|r| r.pane == "w1:p4"));
    // 3. In-flight fork pane NOT prematurely registered.
    assert!(!ledger.agents.iter().any(|r| r.pane == "w1:p5-fork"));
    // 4. Rebound sleeper kept `agent-3`, its name and its parent `agent-1`.
    let sleeper = ledger.agents.iter().find(|r| r.id == "agent-3").unwrap();
    assert!(!sleeper.ended);
    assert_eq!(sleeper.pane, "w1:p3-new");
    assert_eq!(sleeper.name.as_deref(), Some("sleeper"));
    assert_eq!(sleeper.parent.as_deref(), Some("agent-1"));
    assert_eq!(
        ledger
            .agents
            .iter()
            .filter(|r| !r.ended && r.pane == "w1:p3-new")
            .count(),
        1
    );
    // 5. Succeeded child inherited `parent: Some("agent-1")`, never became an orphan root.
    let old_child = ledger.agents.iter().find(|r| r.id == "agent-2").unwrap();
    assert!(old_child.ended);
    let successor_id = old_child.successor.as_deref().expect("successor recorded");
    let successor = ledger.agents.iter().find(|r| r.id == successor_id).unwrap();
    assert!(!successor.ended);
    assert_eq!(successor.parent.as_deref(), Some("agent-1"));
    assert_eq!(
        ledger
            .agents
            .iter()
            .filter(|r| !r.ended && r.pane == "w1:p2")
            .count(),
        1
    );

    drop(worker);
}

/// Regression checks for caps, Hide's own identities, and UI presentation:
/// - Evicts oldest ended record at the 2048 registration cap.
/// - Refuses cleanly without corrupting the ledger when all 2048 records are live.
/// - Uses zero slots of the 64-slot `identity_waits` cap.
/// - Ignores code-owned identities (`hide:memory`, `hide:thread:*`, operator).
/// - Leaves `HideStarted` (Hide AI / Bot ownership) and `OverviewGraphSnapshot` unchanged.
#[test]
fn observed_registration_respects_caps_hide_owned_identities_and_presentation() {
    use crate::coordination::{AGENT_LIMIT, Held, register_observed, started::hide_started};
    use crate::delivery::ledger::Ledger;

    let make = |n: usize, ended: bool| AgentRecord {
        id: format!("agent-{n}"),
        name: None,
        machine: crate::node::TEST_NODE.into(),
        host_scope: "fixture".into(),
        native_machine: "fixture-machine".into(),
        session: format!("sess-{n}"),
        instance: format!("w1:p{n}"),
        pane: format!("w1:p{n}"),
        parent: None,
        origin: None,
        project: None,
        actor: Actor {
            pane_id: format!("w1:p{n}"),
            name: format!("w1:p{n}"),
            kind: "codex".into(),
            device_id: crate::node::TEST_NODE.into(),
            session: crate::engine::tokens::session_digest(&format!("sess-{n}")),
        },
        ended,
        ended_explicitly: false,
        terminal_id: Some(format!("terminal-w1:p{n}")),
        forked: false,
        successor: None,
        end: None,
        said_at: None,
        child_turn: None,
    };

    // 1. Code-owned candidates (Hide AI, Hide Bot thread, operator) are ignored.
    let mut ledger = Ledger::default();
    let hide_ai = crate::coordination::executor::code_owned_record(
        &Actor::hide("memory", crate::node::TEST_NODE),
        "hide:memory",
    )
    .unwrap();
    let bot_thread = crate::coordination::executor::code_owned_record(
        &Actor::desk_thread(7, crate::node::TEST_NODE),
        "hide:thread:7",
    )
    .unwrap();
    let operator = crate::coordination::executor::code_owned_record(
        &Actor::operator(crate::node::TEST_NODE),
        "operator",
    )
    .unwrap();
    let (code_owned_registered, code_owned_capped) = register_observed(
        &mut ledger,
        &[hide_ai, bot_thread, operator],
        &Held::default(),
    );
    assert!(code_owned_registered.is_empty());
    assert!(!code_owned_capped);
    assert!(ledger.agents.is_empty());

    // 2. Unnamed root changes neither HideStarted nor OverviewGraphSnapshot.
    let fresh = make(1, false);
    let (registered, capped) = register_observed(&mut ledger, &[fresh], &Held::default());
    assert_eq!(registered.len(), 1);
    assert!(!capped);
    assert!(ledger.identity_waits.is_empty());
    let started = hide_started(&ledger);
    assert!(started.agents.is_empty());
    assert!(started.bot_work.is_empty());
    assert!(started.tool_work.is_empty());
    let graph = crate::model::OverviewGraphSnapshot::from_ledger(&ledger, 1_000);
    assert!(graph.letters.is_empty());

    // 3. At 2048 registrations with one ended record, room::for_agent evicts
    //    the ended record and registers the new observed agent cleanly.
    let mut full_with_ended = Ledger {
        next_id: (AGENT_LIMIT + 1) as u64,
        agents: (1..=AGENT_LIMIT).map(|n| make(n, n == 1)).collect(),
        ..Default::default()
    };
    let incoming = make(AGENT_LIMIT + 10, false);
    let (added, capped) = register_observed(&mut full_with_ended, &[incoming], &Held::default());
    assert_eq!(added.len(), 1);
    assert!(!capped);
    assert_eq!(full_with_ended.agents.len(), AGENT_LIMIT);
    assert!(!full_with_ended.agents.iter().any(|r| r.id == "agent-1"));
    assert!(full_with_ended.identity_waits.is_empty());
    full_with_ended.validate().unwrap();

    // 4. At 2048 ALL-live registrations, register_observed refuses cleanly
    //    without dropping any live record or corrupting the ledger.
    let mut full_live = Ledger {
        next_id: (AGENT_LIMIT + 1) as u64,
        agents: (1..=AGENT_LIMIT).map(|n| make(n, false)).collect(),
        ..Default::default()
    };
    let extra = make(AGENT_LIMIT + 20, false);
    let (refused, capped) = register_observed(&mut full_live, &[extra], &Held::default());
    assert!(refused.is_empty());
    assert!(capped);
    assert_eq!(full_live.agents.len(), AGENT_LIMIT);
    full_live.validate().unwrap();
}

fn wait_for_ledger(
    runtime: &Arc<Mutex<Runtime>>,
    what: &str,
    predicate: impl Fn(&crate::delivery::ledger::Ledger) -> bool,
) -> Arc<crate::delivery::ledger::Ledger> {
    wait_for(what, || {
        runtime
            .lock()
            .unwrap()
            .delivery_state()
            .ok()
            .is_some_and(|ledger| predicate(&ledger))
    });
    runtime.lock().unwrap().delivery_state().unwrap()
}

fn wait_for_registration(runtime: &Arc<Mutex<Runtime>>, pane: &str, session: &str) -> String {
    let ledger = wait_for_ledger(runtime, &format!("live registration for {pane}"), |l| {
        l.agents
            .iter()
            .any(|r| !r.ended && r.pane == pane && r.session == session)
    });
    ledger
        .agents
        .iter()
        .find(|r| !r.ended && r.pane == pane && r.session == session)
        .unwrap()
        .id
        .clone()
}

fn start_store_fixture(
    root: &std::path::Path,
) -> (
    Arc<Mutex<Runtime>>,
    crate::delivery::worker::Client,
    Worker,
    Arc<FakeEngine<'static>>,
    String,
) {
    let (runtime, _, _, path) = fixture(root);
    let fake = FakeEngine::start(|method, _| panic!("unexpected engine call: {method}"));
    let scope = fake.scope().to_str().unwrap().to_owned();
    let (worker, client) =
        Worker::store(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
    {
        let mut guard = runtime.lock().unwrap();
        guard.install_mission_store(
            crate::mission_store::MissionStore::new(root),
            crate::mission_store::Restored::Fresh,
        );
        guard.install_delivery_client(client.clone());
        set_live(&mut guard, Some(&fake));
    }
    (runtime, client, worker, fake, scope)
}

/// S1 regression: exiting an agent (`agent_exited`) or restarting without
/// auto-resume (`agent_not_resumed`) and then resuming the same session in
/// the same pane must register a fresh unnamed root instead of staying stuck
/// on `participant_ended`. Explicit `hide agent end --keep-pane` sets
/// `ended_explicitly` and is NOT resurrected.
#[test]
fn resumed_agent_in_same_pane_after_exit_or_not_resumed_registers_again() {
    let dir = tempfile::tempdir().unwrap();
    let (runtime, client, worker, _fake, scope) = start_store_fixture(dir.path());
    let node = crate::node::TEST_NODE;
    let pane = "w1:p2";
    let session = "sess-same-pane-resume";
    add_tab_pane(&mut runtime.lock().unwrap(), pane);

    // 1. Initial UI-opened session registers automatically.
    {
        let mut guard = runtime.lock().unwrap();
        let payload = observed_payload(
            vec![agent_entry(pane, None, "codex", Some(session))],
            vec![pane_entry(pane)],
        );
        guard.observe_delivery_laid(node, &payload, Some(&scope), None);
    }
    let first_id = wait_for_registration(&runtime, pane, session);
    assert_eq!(
        run_command(
            &runtime,
            node,
            pane,
            Command::Agents {
                command: AgentCommand::Show { id: "here".into() },
            }
        )
        .unwrap()["id"],
        first_id
    );

    // 2. Agent exits to shell (`NoAgent::Exited` -> `agent_exited`, not explicit).
    {
        let mut guard = runtime.lock().unwrap();
        let mut shell = observed_payload(vec![], vec![pane_entry(pane)]);
        shell.panes[0].no_agent = Some(crate::session_sync::NoAgent::Exited);
        guard.observe_delivery_laid(node, &shell, Some(&scope), None);
    }
    let _ = client.submit(crate::delivery::worker::Effect::Upkeep, WITHIN);
    let ended_first = wait_for_ledger(&runtime, "agent_exited ends first registration", |l| {
        l.agents
            .iter()
            .any(|r| r.id == first_id && r.ended && !r.ended_explicitly)
    });
    assert!(
        ended_first
            .agents
            .iter()
            .any(|r| r.id == first_id && r.ended && !r.ended_explicitly)
    );

    // 3. Operator resumes the same session in the SAME pane.
    {
        let mut guard = runtime.lock().unwrap();
        let payload = observed_payload(
            vec![agent_entry(pane, None, "codex", Some(session))],
            vec![pane_entry(pane)],
        );
        guard.observe_delivery_laid(node, &payload, Some(&scope), None);
    }
    let second_id = wait_for_registration(&runtime, pane, session);
    assert_ne!(
        second_id, first_id,
        "resumed execution gets a fresh live id"
    );
    assert_eq!(
        run_command(
            &runtime,
            node,
            pane,
            Command::Agents {
                command: AgentCommand::Show { id: "here".into() },
            }
        )
        .unwrap()["id"],
        second_id
    );

    // 4. Restart restores the pane as a shell (`NoAgent::NotResumed` -> `agent_not_resumed`).
    {
        let mut guard = runtime.lock().unwrap();
        guard.begin_delivery_pane_read(node);
        let mut restored = observed_payload(vec![], vec![pane_entry(pane)]);
        restored.panes[0].no_agent = Some(crate::session_sync::NoAgent::NotResumed(
            crate::session_sync::NotResumed {
                pane_id: pane.into(),
                agent: "codex".into(),
                session: Some(session.into()),
                why: "restart".into(),
            },
        ));
        guard.observe_delivery_laid(node, &restored, Some(&scope), None);
    }
    let _ = client.submit(crate::delivery::worker::Effect::Upkeep, WITHIN);
    wait_for_ledger(
        &runtime,
        "agent_not_resumed ends second registration",
        |l| {
            l.agents
                .iter()
                .any(|r| r.id == second_id && r.ended && !r.ended_explicitly)
        },
    );

    // 5. Operator manually resumes the same session in the same pane -> registers again!
    {
        let mut guard = runtime.lock().unwrap();
        let payload = observed_payload(
            vec![agent_entry(pane, None, "codex", Some(session))],
            vec![pane_entry(pane)],
        );
        guard.observe_delivery_laid(node, &payload, Some(&scope), None);
    }
    let third_id = wait_for_registration(&runtime, pane, session);
    assert_ne!(third_id, second_id);
    assert_eq!(
        run_command(
            &runtime,
            node,
            pane,
            Command::Agents {
                command: AgentCommand::Show { id: "here".into() },
            }
        )
        .unwrap()["id"],
        third_id
    );

    // 6. Explicit `hide agent end --keep-pane` sets `ended_explicitly` and stays ended.
    let end_actor = runtime.lock().unwrap().delivery_observations[pane]
        .actor
        .clone();
    client
        .submit(
            crate::delivery::worker::Effect::Agents {
                authority: authority(&end_actor),
                actor: end_actor,
                mutation: Box::new(crate::coordination::Mutation::End {
                    id: third_id.clone(),
                    actor: None,
                }),
            },
            WITHIN,
        )
        .unwrap();
    wait_for_ledger(&runtime, "explicit end sets ended_explicitly", |l| {
        l.agents
            .iter()
            .any(|r| r.id == third_id && r.ended && r.ended_explicitly)
    });
    {
        let mut guard = runtime.lock().unwrap();
        let payload = observed_payload(
            vec![agent_entry(pane, None, "codex", Some(session))],
            vec![pane_entry(pane)],
        );
        guard.observe_delivery_laid(node, &payload, Some(&scope), None);
    }
    let _ = client.submit(crate::delivery::worker::Effect::Upkeep, WITHIN);
    let ledger = runtime.lock().unwrap().delivery_state().unwrap();
    assert!(!ledger.agents.iter().any(|r| !r.ended && r.pane == pane));
    let show_ended = run_command(
        &runtime,
        node,
        pane,
        Command::Agents {
            command: AgentCommand::Show { id: "here".into() },
        },
    );
    assert_eq!(show_ended.unwrap_err(), "participant_ended");

    drop(worker);
}

/// S2 regression: during single/multi-pane Reopen closed AND tree Reopen, a
/// reopened pane's session may publish BEFORE `ingest_reopen_result` fills
/// `reopen_continuations`. `reopen_held_registrations()` must hold the
/// conversation across the entire close-to-reopen window so no competing
/// unnamed root steals the pane and the original id/name/parent/watch rebind.
#[test]
fn reopen_closed_and_tree_reopen_keep_original_registration_before_reopen_finishes() {
    use super::agent_sleep::{delivery_agent, delivery_panes};
    use super::tree_close::leave;
    use super::tree_reopen::{capture_started, registered_tree, registration_of, session_of};

    // --- Part A: single/multi-pane Reopen closed race ---
    let dir = tempfile::tempdir().unwrap();
    let rt = registered_tree();
    let initial_ledger = rt.delivery_state().unwrap();
    let path = dir.path().join("reopen-single.sqlite3");
    let (mut store, empty, _) = crate::delivery::store::LedgerStore::open(&path).unwrap();
    store.write(&empty, &initial_ledger).unwrap();
    drop(store);
    let runtime = Arc::new(Mutex::new(rt));
    let (worker, client) =
        Worker::store(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
    runtime
        .lock()
        .unwrap()
        .install_delivery_client(client.clone());

    let node = crate::node::TEST_NODE.to_owned();
    let open = ["w1:p1", "w1:p3", "w1:p4", "w5:p5"];
    {
        let mut guard = runtime.lock().unwrap();
        guard.dispatch_json(
            &serde_json::to_vec(&json!({
                "schema_version": SCHEMA_VERSION,
                "kind": "close_pane",
                "payload": {"pane_id": "w1:p2", "confirmed": true}
            }))
            .unwrap(),
        );
        capture_started(&mut guard);
        leave(&mut guard, &open);
        let agents = open
            .iter()
            .map(|p| delivery_agent(registration_of(p), p, "claude", &session_of(p)))
            .collect::<Vec<_>>();
        guard.observe_delivery_laid(&node, &delivery_panes(agents), Some("scope"), None);
        assert_eq!(guard.recent_closed.len(), 1);
        assert!(guard.reopen_continuations.is_empty());

        // C1: while the item merely sits on `recent_closed` (no reopen active,
        // `reopen_settled` empty), manually resuming that conversation in
        // another pane `w1:p99` is NOT blocked.
        let mut manual_resume = open
            .iter()
            .map(|p| delivery_agent(registration_of(p), p, "claude", &session_of(p)))
            .collect::<Vec<_>>();
        manual_resume.push(agent_entry(
            "w1:p99",
            Some("manual-resume"),
            "claude",
            Some(&session_of("w1:p2")),
        ));
        guard.observe_delivery_laid(&node, &delivery_panes(manual_resume), Some("scope"), None);
        assert!(
            guard
                .delivery_observed_registrations()
                .iter()
                .any(|r| r.pane == "w1:p99"),
            "an idle recent_closed entry must not block manual resume in another pane"
        );
        // Clear `w1:p99` back to just the open panes before testing active reopen.
        let reset_agents = open
            .iter()
            .map(|p| delivery_agent(registration_of(p), p, "claude", &session_of(p)))
            .collect::<Vec<_>>();
        guard.observe_delivery_laid(&node, &delivery_panes(reset_agents), Some("scope"), None);

        // Once Reopen closed is actively under way (`settle_reopen` marks
        // `reopen_settled` before any agent starts), publishing reopened pane
        // `w1:p12` with `agent-2`'s session BEFORE `ingest_reopen_result` runs
        // MUST hold it so no competing unnamed root steals the pane.
        guard.reopen_settled.insert("agent-2".into());
        let mut with_reopened = open
            .iter()
            .map(|p| delivery_agent(registration_of(p), p, "claude", &session_of(p)))
            .collect::<Vec<_>>();
        with_reopened.push(agent_entry(
            "w1:p12",
            Some("reopen-agent"),
            "claude",
            Some(&session_of("w1:p2")),
        ));
        guard.observe_delivery_laid(&node, &delivery_panes(with_reopened), Some("scope"), None);
        assert!(
            guard.delivery_observed_registrations().is_empty(),
            "reopen_settled must hold w1:p12 before ingest_reopen_result runs"
        );
    }
    let _ = client.submit(crate::delivery::worker::Effect::Upkeep, WITHIN);
    {
        let ledger = runtime.lock().unwrap().delivery_state().unwrap();
        assert!(
            !ledger.agents.iter().any(|r| r.pane == "w1:p12"),
            "no competing unnamed root may be created in w1:p12 before reopen finishes"
        );
        let original = ledger.agents.iter().find(|r| r.id == "agent-2").unwrap();
        assert!(!original.ended);
        assert_eq!(original.parent.as_deref(), Some("agent-1"));
    }

    // Finish the reopen (`reopen_closed` + `ingest_reopen_result`) and observe again:
    // the original `agent-2` rebinds to `w1:p12`, keeping id, name, parent, watch!
    {
        let mut guard = runtime.lock().unwrap();
        let item = guard.recent_closed.back().cloned().unwrap();
        assert!(guard.reopen_closed());
        let request = crate::recent_closed::reopen::ReopenRequest {
            item,
            workspace_exists: true,
            tab_exists: true,
            fallback_pane_id: None,
            owner: None,
            codex_daemon: crate::codex_launch::CodexDaemon::Unknown,
            permissions: Default::default(),
        };
        let registration = request
            .item
            .held_registrations()
            .into_iter()
            .next()
            .cloned();
        let result = Ok(
            crate::recent_closed::reopen::FileReopenResultOrEngine::Engine(
                crate::recent_closed::reopen::ReopenOutcome {
                    tab_id: Some("w1:t12".into()),
                    consumed: true,
                    focused_pane_id: Some("w1:p12".into()),
                    notices: Vec::new(),
                    agents: vec![crate::recent_closed::reopen::ReopenedAgent {
                        pane_id: "w1:p12".into(),
                        kind: "claude".into(),
                        name: "reopen-agent".into(),
                        launch: Default::default(),
                        session_id: Some(session_of("w1:p2")),
                        profile: None,
                        registration,
                    }],
                },
            ),
        );
        guard.ingest_reopen_result(&request, result);
        let mut with_reopened = open
            .iter()
            .map(|p| delivery_agent(registration_of(p), p, "claude", &session_of(p)))
            .collect::<Vec<_>>();
        with_reopened.push(agent_entry(
            "w1:p12",
            Some("reopen-agent"),
            "claude",
            Some(&session_of("w1:p2")),
        ));
        guard.observe_delivery_laid(&node, &delivery_panes(with_reopened), Some("scope"), None);
        guard.advance_reopens();
    }
    let _ = client.submit(crate::delivery::worker::Effect::Upkeep, WITHIN);
    let ledger = wait_for_ledger(&runtime, "agent-2 rebinds to w1:p12", |l| {
        l.agents
            .iter()
            .any(|r| r.id == "agent-2" && !r.ended && r.pane == "w1:p12")
    });
    let continued = ledger.agents.iter().find(|r| r.id == "agent-2").unwrap();
    assert_eq!(continued.name.as_deref(), Some("agent-2"));
    assert_eq!(continued.parent.as_deref(), Some("agent-1"));
    assert!(
        ledger.watches.iter().any(|w| w.target.pane_id == "w1:p12"),
        "watch followed agent-2 to w1:p12"
    );
    assert_eq!(
        ledger
            .agents
            .iter()
            .filter(|r| !r.ended && r.pane == "w1:p12")
            .count(),
        1
    );
    drop(worker);

    // --- Part B: tree Reopen closed race (ClosedItem::Tree in recent_closed) ---
    let mut tree_rt = registered_tree();
    tree_rt.dispatch_json(
        &serde_json::to_vec(&json!({
            "schema_version": SCHEMA_VERSION,
            "kind": "close_tree",
            "payload": {
                "target": {"kind": "pane", "pane_id": "w1:p1"},
                "pane_ids": ["w1:p2", "w1:p3", "w1:p4"],
                "confirmed": true
            }
        }))
        .unwrap(),
    );
    for present in [
        &["w1:p1", "w1:p2", "w1:p4", "w5:p5"][..],
        &["w1:p1", "w5:p5"],
        &["w5:p5"],
    ] {
        capture_started(&mut tree_rt);
        leave(&mut tree_rt, present);
        let agents = present
            .iter()
            .map(|p| delivery_agent(registration_of(p), p, "claude", &session_of(p)))
            .collect::<Vec<_>>();
        tree_rt.observe_delivery_laid(&node, &delivery_panes(agents), Some("scope"), None);
    }
    assert!(matches!(
        tree_rt.recent_closed.back(),
        Some(ClosedItem::Tree { .. })
    ));
    // `settle_reopen` records tree members in `reopen_settled` before any
    // member agent starts.
    tree_rt.reopen_settled.insert("agent-2".into());
    let tree_with_early = vec![
        delivery_agent(
            registration_of("w5:p5"),
            "w5:p5",
            "claude",
            &session_of("w5:p5"),
        ),
        agent_entry(
            "w1:p22",
            Some("reopen-tree-member"),
            "claude",
            Some(&session_of("w1:p2")),
        ),
    ];
    tree_rt.observe_delivery_laid(&node, &delivery_panes(tree_with_early), Some("scope"), None);
    assert!(
        tree_rt.delivery_observed_registrations().is_empty(),
        "active tree reopen in reopen_settled must hold member's conversation before ingest_reopen_result"
    );
}

/// O1 regression: `hide agent register --parent <id> --name <name>` can claim
/// and name a fresh, uncollaborated unnamed auto-registered root in place
/// (keeping its id), while rejecting self-parenting or claiming a root that
/// already collaborated (e.g. sent or received a letter).
#[test]
fn register_parent_claims_fresh_unnamed_root_and_rejects_collaborated_root() {
    let dir = tempfile::tempdir().unwrap();
    let (runtime, client, worker, _fake, scope) = start_store_fixture(dir.path());
    let node = crate::node::TEST_NODE;
    {
        let mut guard = runtime.lock().unwrap();
        add_tab_pane(&mut guard, "w1:p1");
        add_tab_pane(&mut guard, "w1:p2");
        add_tab_pane(&mut guard, "w1:p3");
        let payload = observed_payload(
            vec![
                agent_entry("w1:p1", None, "claude", Some("sess-parent")),
                agent_entry("w1:p2", None, "codex", Some("sess-fresh-child")),
                agent_entry("w1:p3", None, "codex", Some("sess-collab-child")),
            ],
            vec![
                pane_entry("w1:p1"),
                pane_entry("w1:p2"),
                pane_entry("w1:p3"),
            ],
        );
        guard.observe_delivery_laid(node, &payload, Some(&scope), None);
    }
    let parent_id = wait_for_registration(&runtime, "w1:p1", "sess-parent");
    let fresh_id = wait_for_registration(&runtime, "w1:p2", "sess-fresh-child");
    let collab_id = wait_for_registration(&runtime, "w1:p3", "sess-collab-child");

    let (parent_actor, fresh_actor, collab_actor) = {
        let guard = runtime.lock().unwrap();
        (
            guard.delivery_observations["w1:p1"].actor.clone(),
            guard.delivery_observations["w1:p2"].actor.clone(),
            guard.delivery_observations["w1:p3"].actor.clone(),
        )
    };

    let make_reg =
        |pane: &str, sess: &str, name: &str, parent: Option<&str>, actor: Actor| AgentRecord {
            id: String::new(),
            name: Some(name.into()),
            machine: node.into(),
            host_scope: scope.clone(),
            native_machine: "fixture-machine".into(),
            session: sess.into(),
            instance: pane.into(),
            terminal_id: Some(format!("terminal-{pane}")),
            pane: pane.into(),
            parent: parent.map(str::to_owned),
            origin: None,
            project: Some("/checkouts/fixture".into()),
            actor,
            ended: false,
            ended_explicitly: false,
            forked: false,
            successor: None,
            end: None,
            said_at: None,
            child_turn: None,
        };

    // 1. `--check` with `--parent` succeeds read-only without mutating the record.
    let checked = client
        .submit(
            crate::delivery::worker::Effect::Agents {
                authority: authority(&parent_actor),
                actor: parent_actor.clone(),
                mutation: Box::new(crate::coordination::Mutation::Register {
                    record: make_reg(
                        "w1:p2",
                        "sess-fresh-child",
                        "worker-a",
                        Some(&parent_id),
                        fresh_actor.clone(),
                    ),
                    check: true,
                }),
            },
            WITHIN,
        )
        .unwrap();
    assert_eq!(checked["registered"], false);
    assert_eq!(checked["name"], "worker-a");
    {
        let ledger = runtime.lock().unwrap().delivery_state().unwrap();
        let untouched = ledger.agents.iter().find(|r| r.id == fresh_id).unwrap();
        assert_eq!(untouched.name, None);
        assert_eq!(untouched.parent, None);
    }

    // 2. Actual `register --parent <parent_id> --name worker-a` claims & names in place.
    let claimed = client
        .submit(
            crate::delivery::worker::Effect::Agents {
                authority: authority(&parent_actor),
                actor: parent_actor.clone(),
                mutation: Box::new(crate::coordination::Mutation::Register {
                    record: make_reg(
                        "w1:p2",
                        "sess-fresh-child",
                        "worker-a",
                        Some(&parent_id),
                        fresh_actor,
                    ),
                    check: false,
                }),
            },
            WITHIN,
        )
        .unwrap();
    assert_eq!(claimed["id"], fresh_id);
    assert_eq!(claimed["name"], "worker-a");
    assert_eq!(claimed["parent"], parent_id);

    // 3. Self-parenting an unnamed root is refused `registration_conflict`.
    let self_parent = client.submit(
        crate::delivery::worker::Effect::Agents {
            authority: authority(&parent_actor),
            actor: parent_actor.clone(),
            mutation: Box::new(crate::coordination::Mutation::Register {
                record: make_reg(
                    "w1:p1",
                    "sess-parent",
                    "self-parent",
                    Some(&parent_id),
                    parent_actor.clone(),
                ),
                check: false,
            }),
        },
        WITHIN,
    );
    assert_eq!(self_parent.unwrap_err(), "registration_conflict");

    // 4. Once an unnamed root has collaborated (received a letter), `--parent`
    //    must fail with `registration_conflict`.
    let sent = run_command(
        &runtime,
        node,
        "w1:p1",
        Command::Send {
            target: collab_id,
            intent: "collab-touch".into(),
            kind: "request".into(),
            body: "hello before parent claim".into(),
            now: false,
            force: false,
        },
    );
    assert!(sent.is_ok(), "send to collab_id: {sent:?}");
    let refused = client.submit(
        crate::delivery::worker::Effect::Agents {
            authority: authority(&parent_actor),
            actor: parent_actor.clone(),
            mutation: Box::new(crate::coordination::Mutation::Register {
                record: make_reg(
                    "w1:p3",
                    "sess-collab-child",
                    "too-late",
                    Some(&parent_id),
                    collab_actor,
                ),
                check: false,
            }),
        },
        WITHIN,
    );
    assert_eq!(refused.unwrap_err(), "registration_conflict");

    // 5. C3: an unnamed root acting as an open mission's Conductor (with NO
    //    workers and NO letters yet) is held by `holds.held()` and MUST NOT be
    //    claimed with `--parent`.
    {
        let mut guard = runtime.lock().unwrap();
        add_tab_pane(&mut guard, "w1:p4");
        add_tab_pane(&mut guard, "w1:p5");
        let payload = observed_payload(
            vec![
                agent_entry("w1:p1", None, "claude", Some("sess-parent")),
                agent_entry("w1:p2", None, "codex", Some("sess-fresh-child")),
                agent_entry("w1:p3", None, "codex", Some("sess-collab-child")),
                agent_entry("w1:p4", None, "codex", Some("sess-conductor")),
                agent_entry("w1:p5", None, "codex", Some("sess-unreadable-book")),
            ],
            vec![
                pane_entry("w1:p1"),
                pane_entry("w1:p2"),
                pane_entry("w1:p3"),
                pane_entry("w1:p4"),
                pane_entry("w1:p5"),
            ],
        );
        guard.observe_delivery_laid(node, &payload, Some(&scope), None);
    }
    let _conductor_id = wait_for_registration(&runtime, "w1:p4", "sess-conductor");
    let _book_id = wait_for_registration(&runtime, "w1:p5", "sess-unreadable-book");
    let (conductor_actor, book_actor) = {
        let mut guard = runtime.lock().unwrap();
        let c_actor = guard.delivery_observations["w1:p4"].actor.clone();
        let b_actor = guard.delivery_observations["w1:p5"].actor.clone();
        guard
            .worktree_catalog
            .projects
            .push(crate::model::ProjectWorktreesSnapshot {
                root_path: "/checkouts/fixture".into(),
                ..Default::default()
            });
        let ctx = guard
            .workspace_control_query(node, "w1:p4", crate::workspace_control::Query::Info)
            .unwrap()
            .context;
        guard
            .mission_command(
                node,
                "w1:p4",
                &ctx,
                serde_json::from_value(json!({"op": "create", "title": "Hold Conductor"})).unwrap(),
            )
            .unwrap();
        (c_actor, b_actor)
    };
    let conductor_claim = client.submit(
        crate::delivery::worker::Effect::Agents {
            authority: authority(&parent_actor),
            actor: parent_actor.clone(),
            mutation: Box::new(crate::coordination::Mutation::Register {
                record: make_reg(
                    "w1:p4",
                    "sess-conductor",
                    "steal-conductor",
                    Some(&parent_id),
                    conductor_actor,
                ),
                check: false,
            }),
        },
        WITHIN,
    );
    assert_eq!(
        conductor_claim.unwrap_err(),
        "registration_conflict",
        "open mission Conductor must not be claimed with --parent"
    );

    // 6. C3: when the mission book cannot be read, `--parent` claim is
    //    conservatively refused.
    drop(runtime.lock().unwrap().missions.store.take());
    let unread_claim = client.submit(
        crate::delivery::worker::Effect::Agents {
            authority: authority(&parent_actor),
            actor: parent_actor,
            mutation: Box::new(crate::coordination::Mutation::Register {
                record: make_reg(
                    "w1:p5",
                    "sess-unreadable-book",
                    "unread-book",
                    Some(&parent_id),
                    book_actor,
                ),
                check: false,
            }),
        },
        WITHIN,
    );
    assert_eq!(
        unread_claim.unwrap_err(),
        "registration_conflict",
        "unreadable mission store must refuse --parent claim conservatively"
    );

    drop(worker);
}

/// O2 + M1 regression: run the REAL `delivery::worker` store loop at BOTH the
/// 2048 all-live cap AND the 16 MiB `FILE_LIMIT` size cap. Observed
/// registration must back out cleanly without failing batched requests
/// (such as `End` or `Cancel` that free room), and resume automatically once
/// room opens up.
#[test]
fn store_loop_handles_2048_and_16mib_caps_without_failing_batches() {
    use crate::coordination::AGENT_LIMIT;
    use crate::delivery::FILE_LIMIT;
    use crate::delivery::ledger::Ledger;

    let node = crate::node::TEST_NODE;
    let make_agent = |n: usize, scope: &str| AgentRecord {
        id: format!("agent-{n}"),
        name: None,
        machine: node.into(),
        host_scope: scope.into(),
        native_machine: "fixture-machine".into(),
        session: format!("sess-cap-{n}"),
        instance: format!("w1:p{n}"),
        pane: format!("w1:p{n}"),
        parent: None,
        origin: None,
        project: None,
        actor: Actor {
            pane_id: format!("w1:p{n}"),
            name: format!("w1:p{n}"),
            kind: "codex".into(),
            device_id: node.into(),
            session: crate::engine::tokens::session_digest(&format!("sess-cap-{n}")),
        },
        ended: false,
        ended_explicitly: false,
        terminal_id: Some(format!("terminal-w1:p{n}")),
        forked: false,
        successor: None,
        end: None,
        said_at: None,
        child_turn: None,
    };

    // --- Part A: real store loop at 2048 all-live cap ---
    {
        let dir = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(dir.path());
        let fake = FakeEngine::start(|method, _| panic!("unexpected engine call: {method}"));
        let scope = fake.scope().to_str().unwrap().to_owned();
        let full_2048 = Ledger {
            next_id: (AGENT_LIMIT + 1) as u64,
            agents: (1..=AGENT_LIMIT).map(|n| make_agent(n, &scope)).collect(),
            ..Default::default()
        };
        let (mut store, empty, _) = crate::delivery::store::LedgerStore::open(&path).unwrap();
        store.write(&empty, &full_2048).unwrap();
        drop(store);

        let (worker, client) =
            Worker::store(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
        {
            let mut guard = runtime.lock().unwrap();
            guard.install_mission_store(
                crate::mission_store::MissionStore::new(dir.path()),
                crate::mission_store::Restored::Fresh,
            );
            guard.install_delivery_client(client.clone());
            set_live(&mut guard, Some(&fake));
            add_tab_pane(&mut guard, "w1:p1");
            add_tab_pane(&mut guard, "w1:p9999");
            guard.delivery_ledger = Ok(Arc::new(full_2048));
            let payload = observed_payload(
                vec![
                    agent_entry("w1:p1", None, "codex", Some("sess-cap-1")),
                    agent_entry("w1:p9999", None, "codex", Some("sess-overflow")),
                ],
                vec![pane_entry("w1:p1"), pane_entry("w1:p9999")],
            );
            guard.observe_delivery_laid(node, &payload, Some(&scope), None);
        }
        client
            .submit(crate::delivery::worker::Effect::Upkeep, WITHIN)
            .unwrap();
        let after_cap = runtime.lock().unwrap().delivery_state().unwrap();
        assert_eq!(after_cap.agents.len(), AGENT_LIMIT);
        assert!(!after_cap.agents.iter().any(|r| r.pane == "w1:p9999"));

        // An `End` command in a batch STILL succeeds while capped and frees a slot!
        let end_target = after_cap.agents[0].actor.clone();
        client
            .submit(
                crate::delivery::worker::Effect::Agents {
                    authority: authority(&end_target),
                    actor: end_target,
                    mutation: Box::new(crate::coordination::Mutation::End {
                        id: "agent-1".into(),
                        actor: None,
                    }),
                },
                WITHIN,
            )
            .unwrap();
        let _ = client.submit(crate::delivery::worker::Effect::Upkeep, WITHIN);
        let overflow_id = wait_for_registration(&runtime, "w1:p9999", "sess-overflow");
        assert!(overflow_id.starts_with("agent-"));
        drop(worker);
    }

    // --- Part B: real store loop at 16 MiB FILE_LIMIT with non-droppable open letters ---
    {
        let dir = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(dir.path());
        let fake = FakeEngine::start(|method, _| panic!("unexpected engine call: {method}"));
        let scope = fake.scope().to_str().unwrap().to_owned();
        let mut big = Ledger {
            next_id: 10_000,
            agents: vec![make_agent(1, &scope), make_agent(2, &scope)],
            ..Default::default()
        };
        let a1 = big.agents[0].actor.clone();
        let a2 = big.agents[1].actor.clone();
        let now = crate::delivery::worker::now();
        let pad = "x".repeat(crate::delivery::BODY_LIMIT);
        // One open 16 KiB letter (`first_letter_id`) plus live spawn records
        // holding briefs (`agent-2` is live, so none can be dropped) pack the
        // ledger right below `FILE_LIMIT` while passing `validate()`.
        crate::delivery::mailbox::send(&mut big, &a1, &a2, "pad-1", &pad, "request", None, now)
            .unwrap();
        let first_letter_id = big.letters[0].id.clone();
        crate::coordination::room::tests::fill_with_briefs(&mut big, "agent-2", 100);
        big.validate().unwrap();
        assert!(big.size().unwrap() <= FILE_LIMIT);
        let mut probe = big.clone();
        probe.agents.push(make_agent(500, &scope));
        assert!(
            probe.size().unwrap() > FILE_LIMIT,
            "seeded ledger must cross FILE_LIMIT when one agent is added (size={}, probe={})",
            big.size().unwrap(),
            probe.size().unwrap()
        );

        let (mut store, empty, _) = crate::delivery::store::LedgerStore::open(&path).unwrap();
        store.write(&empty, &big).unwrap();
        drop(store);

        let (worker, client) =
            Worker::store(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
        {
            let mut guard = runtime.lock().unwrap();
            guard.install_mission_store(
                crate::mission_store::MissionStore::new(dir.path()),
                crate::mission_store::Restored::Fresh,
            );
            guard.install_delivery_client(client.clone());
            set_live(&mut guard, Some(&fake));
            add_tab_pane(&mut guard, "w1:p1");
            add_tab_pane(&mut guard, "w1:p2");
            add_tab_pane(&mut guard, "w1:p500");
            guard.delivery_ledger = Ok(Arc::new(big));
            let payload = observed_payload(
                vec![
                    agent_entry("w1:p1", None, "codex", Some("sess-cap-1")),
                    agent_entry("w1:p2", None, "codex", Some("sess-cap-2")),
                    agent_entry("w1:p500", None, "codex", Some("sess-500")),
                ],
                vec![
                    pane_entry("w1:p1"),
                    pane_entry("w1:p2"),
                    pane_entry("w1:p500"),
                ],
            );
            guard.observe_delivery_laid(node, &payload, Some(&scope), None);
        }

        // Upkeep backs out w1:p500 cleanly (no ledger.save_failed, no corruption).
        client
            .submit(crate::delivery::worker::Effect::Upkeep, WITHIN)
            .unwrap();
        assert!(
            !runtime
                .lock()
                .unwrap()
                .delivery_state()
                .unwrap()
                .agents
                .iter()
                .any(|r| r.pane == "w1:p500"),
            "observed registration backed out at 16 MiB cap"
        );

        // A batch command that cancels an open letter (freeing ~16 KiB) MUST
        // SUCCEED instead of failing with `capacity`!
        let cancelled = run_command(
            &runtime,
            node,
            "w1:p1",
            Command::Cancel {
                id: first_letter_id,
            },
        );
        assert!(
            cancelled.is_ok(),
            "Cancel must succeed at 16 MiB cap without being poisoned by observed upkeep: {cancelled:?}"
        );

        // Now room can be made from the finished letter and w1:p500 registers!
        let _ = client.submit(crate::delivery::worker::Effect::Upkeep, WITHIN);
        let registered_id = wait_for_registration(&runtime, "w1:p500", "sess-500");
        assert!(registered_id.starts_with("agent-"));
        drop(worker);
    }
}

/// O6 regression:
/// 1. Sending a letter immediately after session observation (before any idle
///    upkeep saved the observed registration) still lands with real `from`/`to`
///    registration ids because upkeep runs before the batch's letter command.
/// 2. Real dormant sleep wake (`agent_sleep.dormant`) and in-flight archive
///    resume (`session_archive.records`) hold their pane/conversation without
///    needing manual `registration_rebinds`.
#[test]
fn letter_before_upkeep_persists_and_real_sleep_and_archive_holds() {
    use crate::agent_sleep::DormantRecord;
    use crate::session_archive::{ArchiveId, ArchiveRecord};

    let dir = tempfile::tempdir().unwrap();
    let (runtime, client, worker, _fake, scope) = start_store_fixture(dir.path());
    let node = crate::node::TEST_NODE;

    // 1. Observe two panes and IMMEDIATELY send a letter from w1:p1 to w1:p2
    //    without waiting for any background upkeep tick first.
    {
        let mut guard = runtime.lock().unwrap();
        add_tab_pane(&mut guard, "w1:p1");
        add_tab_pane(&mut guard, "w1:p2");
        let payload = observed_payload(
            vec![
                agent_entry("w1:p1", None, "codex", Some("sess-fast-1")),
                agent_entry("w1:p2", None, "claude", Some("sess-fast-2")),
            ],
            vec![pane_entry("w1:p1"), pane_entry("w1:p2")],
        );
        guard.observe_delivery_laid(node, &payload, Some(&scope), None);
    }
    let sent = run_command(
        &runtime,
        node,
        "w1:p1",
        Command::Send {
            target: "w1:p2".into(),
            intent: "immediate-after-open".into(),
            kind: "request".into(),
            body: "immediate send".into(),
            now: false,
            force: false,
        },
    )
    .expect("immediate letter after opening must succeed");
    assert!(
        sent["from"]
            .as_str()
            .is_some_and(|id| id.starts_with("agent-")),
        "letter must name sender registration id: {sent}"
    );
    assert!(
        sent["to"]
            .as_str()
            .is_some_and(|id| id.starts_with("agent-")),
        "letter must name recipient registration id: {sent}"
    );

    // 2. Real dormant sleep wake (`agent_sleep.dormant`) and archive resume
    //    (`session_archive.records`) hold their conversations without manual rebinds.
    {
        let mut guard = runtime.lock().unwrap();
        let sleep_actor = Actor {
            pane_id: "w1:p20".into(),
            name: "sleeper".into(),
            kind: "codex".into(),
            device_id: node.into(),
            session: crate::engine::tokens::session_digest("sess-dormant-real"),
        };
        let wake_label_owner =
            hide_session::label_reference_token("codex", "id", "sess-dormant-real").unwrap();
        let dormant: DormantRecord = serde_json::from_value(json!({
            "phase": "starting",
            "revision": 1,
            "node_id": node,
            "connection_generation": 1,
            "old_pane_id": "w1:p20",
            "old_state_change_seq": 1,
            "kind": "codex",
            "native_session_id": "sess-dormant-real",
            "label_owner": wake_label_owner,
            "identity_label": "Sleeper",
            "cwd": "/checkouts/fixture",
            "context": {
                "workspace_id": "workspace",
                "workspace_label": "fixture",
                "workspace_ids_before_close": [],
                "tab_ids_before_close": [],
                "pane_ids_before_close": [],
                "checkout_id": "checkout",
                "checkout_path": "/checkouts/fixture",
                "tab_id": "tab",
                "tab_label": "tab",
                "tab_index": 0,
                "agent_area": null
            },
            "closed": true,
            "wake_pane_id": "w1:p30",
            "since_unix_ms": 1_000,
            "registration": {
                "id": "agent-sleep-held",
                "actor": sleep_actor
            }
        }))
        .unwrap();
        guard
            .snapshot
            .ui_state
            .agent_sleep
            .admit_dormant(dormant)
            .unwrap();

        // C1: a dormant record that is merely `sleeping` (not waking) must NOT
        // block an operator who manually resumes that conversation in another pane.
        let sleeping_actor = Actor {
            pane_id: "w1:p22".into(),
            name: "sleeping-only".into(),
            kind: "codex".into(),
            device_id: node.into(),
            session: crate::engine::tokens::session_digest("sess-sleeping-only"),
        };
        let sleeping_label_owner =
            hide_session::label_reference_token("codex", "id", "sess-sleeping-only").unwrap();
        let sleeping_dormant: DormantRecord = serde_json::from_value(json!({
            "phase": "sleeping",
            "revision": 1,
            "node_id": node,
            "connection_generation": 1,
            "old_pane_id": "w1:p22",
            "old_state_change_seq": 1,
            "kind": "codex",
            "native_session_id": "sess-sleeping-only",
            "label_owner": sleeping_label_owner,
            "identity_label": "SleepingOnly",
            "cwd": "/checkouts/fixture",
            "context": {
                "workspace_id": "workspace",
                "workspace_label": "fixture",
                "workspace_ids_before_close": [],
                "tab_ids_before_close": [],
                "pane_ids_before_close": [],
                "checkout_id": "checkout",
                "checkout_path": "/checkouts/fixture",
                "tab_id": "tab",
                "tab_label": "tab",
                "tab_index": 0,
                "agent_area": null
            },
            "closed": true,
            "wake_pane_id": null,
            "since_unix_ms": 1_000,
            "registration": {
                "id": "agent-sleeping-only",
                "actor": sleeping_actor
            }
        }))
        .unwrap();
        guard
            .snapshot
            .ui_state
            .agent_sleep
            .admit_dormant(sleeping_dormant)
            .unwrap();

        let archive_actor = Actor {
            pane_id: "w1:p21".into(),
            name: "archived".into(),
            kind: "claude".into(),
            device_id: node.into(),
            session: crate::engine::tokens::session_digest("sess-archive-real"),
        };
        let archive_id = ArchiveId::new().unwrap();
        let archive_record: ArchiveRecord = serde_json::from_value(json!({
            "phase": "archived",
            "revision": 1,
            "archived_at_unix_ms": 1_000,
            "project_root": "/checkouts/fixture",
            "project_label": "fixture",
            "members": [{
                "machine": node,
                "pane_id": "w1:p21",
                "kind": "claude",
                "native_session_id": "sess-archive-real",
                "checkout_path": "/checkouts/fixture",
                "title": "Archived",
                "pulls": [],
                "registration": {
                    "id": "agent-archive-held",
                    "actor": archive_actor
                },
                "depth": 0,
                "closed": true,
                "resume": {
                    "state": "confirming",
                    "pane_id": "w1:p31",
                    "since_unix_ms": 2_000
                }
            }]
        }))
        .unwrap();
        guard
            .snapshot
            .ui_state
            .session_archive
            .records
            .insert(archive_id, archive_record);

        let payload = observed_payload(
            vec![
                agent_entry("w1:p30", None, "codex", Some("sess-dormant-real")),
                agent_entry("w1:p31", None, "claude", Some("sess-archive-real")),
                agent_entry("w1:p32", None, "codex", Some("sess-sleeping-only")),
            ],
            vec![
                pane_entry("w1:p30"),
                pane_entry("w1:p31"),
                pane_entry("w1:p32"),
            ],
        );
        guard.observe_delivery_laid(node, &payload, Some(&scope), None);
        let queued = guard.delivery_observed_registrations();
        assert!(
            !queued.iter().any(|r| r.pane == "w1:p30"),
            "dormant wake pane must not be queued for observed registration"
        );
        assert!(
            !queued.iter().any(|r| r.pane == "w1:p31"),
            "archive resume pane must not be queued for observed registration"
        );
        assert!(
            queued.iter().any(|r| r.pane == "w1:p32"),
            "a merely Sleeping dormant record must not block manual resume in another pane"
        );
    }

    let _ = client.submit(crate::delivery::worker::Effect::Upkeep, WITHIN);
    drop(worker);
}

/// C2 regression: observing a connected device's pane before its machine id is
/// known (`observed_registration` returns `None`) must mark the pass deferred
/// so that learning the machine id and publishing the IDENTICAL payload still
/// registers the pane automatically.
#[test]
fn device_pane_deferred_until_machine_id_arrives_registers_on_identical_payload() {
    let dir = tempfile::tempdir().unwrap();
    let (runtime, client, worker, _fake, _scope) = start_store_fixture(dir.path());
    let device = "remote-dev";
    let payload = observed_payload(
        vec![agent_entry("w1:p1", None, "codex", Some("sess-dev-late"))],
        vec![pane_entry("w1:p1")],
    );

    // 1. Register device without its machine id yet and publish its session.
    {
        let mut guard = runtime.lock().unwrap();
        guard
            .snapshot
            .ui_state
            .device_registrations
            .push(crate::model::DeviceRegistration {
                id: device.into(),
                label: "Remote Dev".into(),
                origin: crate::model::LinkOrigin::Dialed {
                    ssh_alias: device.into(),
                    naming: crate::model::DeviceNaming::Named,
                },
                host_consent: None,
            });
        guard.observe_delivery_laid(device, &payload, None, None);
        assert!(guard.delivery_observed_registrations().is_empty());
        assert!(
            guard.observed_registrations_deferred,
            "missing machine id must mark observed registration deferred"
        );
    }

    // 2. Machine id arrives; publish the EXACT SAME payload (`identities_moved == false`).
    {
        let mut guard = runtime.lock().unwrap();
        guard
            .device_machine_ids
            .insert(device.into(), "remote-dev-machine-id".into());
        guard.observe_delivery_laid(device, &payload, None, None);
        assert!(
            !guard.delivery_observed_registrations().is_empty(),
            "deferred device pane must queue once its machine id arrives"
        );
    }
    let _ = client.submit(crate::delivery::worker::Effect::Upkeep, WITHIN);
    let ledger = wait_for_ledger(&runtime, "deferred device pane registered", |l| {
        l.agents.iter().any(|r| {
            !r.ended && r.machine == device && r.pane == "w1:p1" && r.session == "sess-dev-late"
        })
    });
    assert!(
        ledger
            .agents
            .iter()
            .any(|r| !r.ended && r.machine == device && r.pane == "w1:p1")
    );
    drop(worker);
}

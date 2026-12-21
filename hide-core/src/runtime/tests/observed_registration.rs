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
    assert!(
        register_observed(
            &mut ledger,
            &[hide_ai, bot_thread, operator],
            &Held::default()
        )
        .is_empty()
    );
    assert!(ledger.agents.is_empty());

    // 2. Unnamed root changes neither HideStarted nor OverviewGraphSnapshot.
    let fresh = make(1, false);
    let registered = register_observed(&mut ledger, &[fresh], &Held::default());
    assert_eq!(registered.len(), 1);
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
    let added = register_observed(&mut full_with_ended, &[incoming], &Held::default());
    assert_eq!(added.len(), 1);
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
    let refused = register_observed(&mut full_live, &[extra], &Held::default());
    assert!(refused.is_empty());
    assert_eq!(full_live.agents.len(), AGENT_LIMIT);
    full_live.validate().unwrap();
}

//! Local commands use the operator identity and keep the pane and parent requirements.

use super::*;
use crate::access::{Call, KeyRoad, Mode, key_hash};
use crate::delivery::worker::Worker;
use crate::delivery::{Actor, Command};
use crate::handle::ChangeNotifier;
use crate::runtime::delivery::tests::{authority, set_live};
use crate::runtime::desk::test_desk_caller;
use crate::workspace_control::{DESK_CALLER, access_caller_id};
use serde_json::{Value, json};

const PANES: [&str; 2] = ["worker", "other"];

pub(super) struct Fixture {
    /// The core's own node, which its agents run on.
    node: &'static str,
    pub(super) runtime: Arc<Mutex<Runtime>>,
    pub(super) ids: std::collections::HashMap<&'static str, String>,
    _worker: Worker,
    _root: tempfile::TempDir,
}

impl Fixture {
    pub(super) fn start() -> Self {
        Self::start_over(tempfile::tempdir().unwrap(), &PANES, &PANES)
    }

    /// [`Fixture::start`] for a core whose own node is `node`: a second
    /// machine's core, whose node id is the device id it says in its hello.
    pub(super) fn start_on(node: &'static str) -> Self {
        Self::start_on_over(tempfile::tempdir().unwrap(), &PANES, &PANES, node)
    }

    /// The fixture over `root`, whose `state` folder may hold what an
    /// earlier core left there.
    pub(super) fn start_in(root: tempfile::TempDir) -> Self {
        Self::start_over(root, &PANES, &PANES)
    }

    /// An engine whose agents run in `panes`, each shown in the tab with its
    /// own terminal `terminal-<pane>`, of which `roots` are registered as
    /// the operator's own agents, over `root`.
    fn start_over(root: tempfile::TempDir, panes: &[&'static str], roots: &[&'static str]) -> Self {
        Self::start_on_over(root, panes, roots, crate::node::TEST_NODE)
    }

    /// [`Fixture::start_over`] on the core's own node `node`.
    fn start_on_over(
        root: tempfile::TempDir,
        panes: &[&'static str],
        roots: &[&'static str],
        node: &'static str,
    ) -> Self {
        let panes = panes.to_vec();
        let (runtime, _, _, path) =
            crate::runtime::delivery::tests::fixture_on(root.path(), "codex", node);
        let native = |pane: &str| {
            json!({"pane_id":pane,"workspace_id":"workspace","tab_id":"tab",
                "terminal_id":format!("terminal-{pane}"),"revision":1,"focused":false,
                "agent_status":"working","agent":"codex",
                "agent_session":{"source":"hook:codex","agent":"codex","kind":"id",
                    "value":format!("{pane}-session")}})
        };
        let listed = panes.clone();
        let fake = FakeEngine::start(move |method, _| {
            assert_eq!(method, "session");
            reply(fake::session(
                json!({"agents": listed.iter().map(|pane| native(pane)).collect::<Vec<_>>()}),
            ))
        });
        let (worker, client) =
            Worker::store(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
        {
            let mut guard = runtime.lock().unwrap();
            guard.install_delivery_client(client);
            // The list the store's upkeep ends a gone tool's records by.
            let (store, stored) = crate::runtime::access::restore(root.path().join("access.json"));
            guard.install_access_store(store, stored);
            set_live(&mut guard, Some(&fake));
            let agents: Vec<Value> = panes
                .iter()
                .map(|pane| {
                    json!({"id":pane,"pane_id":pane,"agent":"codex","agent_status":"working",
                        "state_change_seq":1,
                        "lineage_session":crate::engine::tokens::session_digest(
                            &format!("{pane}-session"))})
                })
                .collect();
            let payload = serde_json::from_value(json!({ "agents": agents })).unwrap();
            guard.observe_delivery_laid(node, &payload, None, None);
            let tab = &mut guard.snapshot.navigator.workspaces[0].checkouts[0].tabs[0];
            let template = tab.panes[0].clone();
            tab.panes = panes
                .iter()
                .map(|pane| {
                    let mut entry = template.clone();
                    entry.id = (*pane).into();
                    entry.terminal_id = Some(format!("terminal-{pane}"));
                    entry
                })
                .collect();
        }
        let mut started = Self {
            node,
            runtime,
            ids: Default::default(),
            _worker: worker,
            _root: root,
        };
        let scope = fake.scope().to_str().unwrap().to_owned();
        for pane in roots.iter().copied() {
            let registered = started
                .agent(
                    pane,
                    Command::Agents {
                        command: crate::coordination::Command::Register {
                            check: false,
                            machine: None,
                            host_scope: scope.clone(),
                            session: format!("{pane}-session"),
                            instance: format!("terminal-{pane}"),
                            name: pane.into(),
                            pane: pane.into(),
                            parent: None,
                            project: None,
                        },
                    },
                )
                .unwrap();
            started
                .ids
                .insert(pane, registered["id"].as_str().unwrap().to_owned());
        }
        started
    }

    /// Ends the core and its store's worker; the folder they ran over.
    pub(super) fn stop(self) -> tempfile::TempDir {
        let Self {
            runtime,
            _worker,
            _root,
            ..
        } = self;
        drop(_worker);
        drop(runtime);
        _root
    }

    /// A command of the agent in `pane`.
    pub(super) fn agent(&self, pane: &str, command: Command) -> Result<Value, String> {
        let mut context = authority(&Actor {
            pane_id: pane.into(),
            name: pane.into(),
            kind: "codex".into(),
            device_id: self.node.into(),
            session: None,
        })
        .context;
        context.device_id = self.node.into();
        let prepared = self
            .runtime
            .lock()
            .unwrap()
            .prepare_delivery(self.node, pane, &context, None, command)?;
        prepared.run(Duration::from_secs(5))
    }

    /// A command of the tool whose connection is `connection`, prepared as
    /// hided hands it over.
    fn prepare_tool(
        &self,
        connection: &str,
        hint: Option<&str>,
        command: Command,
    ) -> Result<crate::delivery::worker::Prepared, String> {
        self.runtime.lock().unwrap().prepare_delivery(
            crate::node::TEST_NODE,
            &access_caller_id(connection, None),
            &crate::access::access_context(crate::node::TEST_NODE, connection),
            hint,
            command,
        )
    }

    pub(super) fn tool(&self, connection: &str, command: Command) -> Result<Value, String> {
        self.prepare_tool(connection, None, command)?
            .run(Duration::from_secs(5))
    }
}

fn send(target: &str, intent: &str) -> Command {
    Command::Send {
        target: target.into(),
        intent: intent.into(),
        body: format!("{intent}: please look"),
        kind: "request".into(),
        now: false,
        force: false,
    }
}

fn spawn(parent: Option<&str>, beside: bool) -> Command {
    Command::Agents {
        command: crate::coordination::Command::Spawn {
            pick: None,
            mission: None,
            plan_node: None,
            plan: None,
            parent: parent.map(str::to_owned),
            machine: None,
            name: "helper".into(),
            intent: "help".into(),
            kind: "codex".into(),
            repo: Some("/checkouts/fixture".into()),
            branch: None,
            path: None,
            args: Vec::new(),
            launch: Default::default(),
            task: None,
            brief: None,
            beside,
            group: None,
            profile: None,
        },
    }
}

#[test]
fn direct_letters_and_replies_use_the_operator_inbox() {
    let fixture = Fixture::start();
    let connection = crate::access::LOCAL.to_owned();
    let worker = fixture.ids["worker"].clone();

    let letter = fixture.tool(&connection, send(&worker, "look")).unwrap();
    assert_eq!(letter["sender"]["name"], crate::delivery::OPERATOR_NAME);
    assert_eq!(letter["sender"]["kind"], crate::delivery::OPERATOR_KIND);
    assert_eq!(letter["recipient"]["pane_id"], "worker");
    let again = fixture.tool(&connection, send(&worker, "look")).unwrap();
    assert_eq!(
        again["id"], letter["id"],
        "the same intent is the same letter"
    );

    let id = letter["id"].as_str().unwrap();
    fixture
        .agent(
            "worker",
            Command::Reply {
                id: id.into(),
                intent: "answer".into(),
                body: "done".into(),
                now: false,
            },
        )
        .unwrap();
    let inbox = fixture
        .tool(&connection, Command::Inbox { bundle: true })
        .unwrap();
    let letters = inbox["letters"].as_array().unwrap();
    assert_eq!(letters.len(), 1, "{inbox}");
    assert_eq!(letters[0]["body"], "done");
    let ack = inbox["ack_command"].as_str().unwrap();
    let bundle = ack.strip_prefix("hide inbox ack ").unwrap();
    fixture
        .tool(
            &connection,
            Command::AckBundle {
                bundle: bundle.into(),
            },
        )
        .unwrap();
    let after = fixture
        .tool(&connection, Command::Inbox { bundle: true })
        .unwrap();
    assert_eq!(after["letters"], json!([]));

    // It follows the agent as Desk does (B21 `watch`).
    let watch = fixture.tool(
        &connection,
        Command::WatchStart {
            target: worker,
            observer: None,
            actor: None,
        },
    );
    assert!(watch.is_ok(), "{watch:?}");
}

/// D8 and its tool form: no agent writes to Desk, or to a tool, first; a
/// code-owned identity hears only replies to its own letters.
#[test]
fn no_agent_writes_first_to_a_tool_or_to_desk() {
    let fixture = Fixture::start();
    let connection = crate::access::LOCAL.to_owned();
    for target in [
        format!("hide:access:{connection}"),
        "hide:access:nightly".to_owned(),
        DESK_CALLER.to_owned(),
    ] {
        let refused = fixture.agent("worker", send(&target, "first"));
        assert_eq!(
            refused.err().as_deref(),
            Some("target_unavailable"),
            "{target}"
        );
    }
}

/// B22, B23, D4: what means an agent in a pane, a parent, Hide's own task or
/// a pane hint is refused for a tool with its own code; Desk's hint too.
#[test]
fn a_tool_is_refused_what_needs_an_agent_a_parent_or_a_pane_hint() {
    let fixture = Fixture::start();
    let connection = crate::access::LOCAL.to_owned();
    let worker = fixture.ids["worker"].clone();
    let refused = |command: Command| fixture.tool(&connection, command).err();
    assert_eq!(
        refused(spawn(Some("here"), false)).as_deref(),
        Some("access_spawn_parent")
    );
    assert_eq!(
        refused(spawn(Some(&worker), false)).as_deref(),
        Some("access_spawn_parent")
    );
    assert_eq!(
        refused(spawn(None, true)).as_deref(),
        Some("access_needs_agent")
    );
    // A spawn with a task is Act's to ask; the task is Hide's own, which
    // the spawn's own rule refuses a tool as it does a pane agent
    // (`coordination::started` tests), not the level.
    let mut tasked = spawn(None, false);
    if let Command::Agents {
        command: crate::coordination::Command::Spawn { task, .. },
    } = &mut tasked
    {
        *task = Some(serde_json::from_value(json!({"kind": "memory_promote"})).unwrap());
    }
    assert!(
        !refused(tasked).is_some_and(|code| code.starts_with("access_")),
        "a task is no level's"
    );
    for command in [
        crate::coordination::Command::AskHumanClear,
        crate::coordination::Command::Adopt {
            id: "agent-1".into(),
        },
        crate::coordination::Command::Show {
            id: crate::coordination::HERE.into(),
        },
    ] {
        assert_eq!(
            refused(Command::Agents { command }).as_deref(),
            Some("access_needs_agent")
        );
    }
    assert_eq!(
        refused(Command::Pull {
            prompt_digest: None,
            session: None,
            point: Default::default(),
            bundle: false,
        })
        .as_deref(),
        Some("access_needs_agent")
    );
    assert_eq!(
        fixture
            .prepare_tool(&connection, Some("worker"), send(&worker, "hinted"))
            .err()
            .as_deref(),
        Some("caller_identity_conflict")
    );

    // D4: Desk's hint is refused the same way, whether Desk runs or not.
    let desk = fixture.runtime.lock().unwrap().prepare_delivery(
        crate::node::TEST_NODE,
        &test_desk_caller(),
        &crate::desk::desk_context(crate::node::TEST_NODE),
        Some("worker"),
        send(&worker, "desk-hinted"),
    );
    assert_eq!(desk.err().as_deref(), Some("caller_identity_conflict"));
}

/// D5: a Desk command whose credential recorded another context than
/// Desk's own is refused as a changed context.
#[test]
fn a_desk_command_under_another_context_is_refused_as_changed() {
    let fixture = Fixture::start();
    fixture.runtime.lock().unwrap().open_test_desk();
    let worker = fixture.ids["worker"].clone();
    let elsewhere = authority(&Actor {
        pane_id: "worker".into(),
        name: "worker".into(),
        kind: "codex".into(),
        device_id: crate::node::TEST_NODE.into(),
        session: None,
    })
    .context;
    let desk = fixture.runtime.lock().unwrap().prepare_delivery(
        crate::node::TEST_NODE,
        &test_desk_caller(),
        &elsewhere,
        None,
        send(&worker, "desk"),
    );
    assert_eq!(desk.err().as_deref(), Some("caller_context_changed"));
}

/// D22: Desk works as a bot of the whole Hide does: it reads panes and
/// missions, and what means an agent in a pane (opening a pane, taking a
/// mission over) is refused it with the table's codes; typing into a pane it
/// did not start and an agent's sleep are refused it too. The missions its
/// thread makes itself are `thread_conductor_tests`' (PRD
/// bot-thread-conductor D-20).
#[test]
fn desk_reads_panes_and_missions_and_takes_no_mission_over() {
    let fixture = Fixture::start();
    fixture.runtime.lock().unwrap().open_test_desk();
    let desk_context = crate::desk::desk_context(crate::node::TEST_NODE);
    let mut runtime = fixture.runtime.lock().unwrap();
    let node = crate::node::TEST_NODE;
    let read = runtime.prepare_pane_command(
        node,
        &test_desk_caller(),
        &desk_context,
        crate::pane_command::PaneCommand::Read {
            pane: "worker".into(),
            lines: 10,
        },
    );
    assert!(read.is_ok(), "{:?}", read.err());
    // It types only into a session its thread started (Hide Bot 2 D-34):
    // anything else would reach a pane with no card in front.
    let typed = runtime.prepare_pane_command(
        node,
        &test_desk_caller(),
        &desk_context,
        crate::pane_command::PaneCommand::Send {
            pane: "worker".into(),
            text: Some("hi".into()),
            keys: Vec::new(),
            enter: false,
            paste: false,
        },
    );
    assert_eq!(
        typed.err().as_deref(),
        Some(crate::access::DESK_NOT_OWN_PANE)
    );
    let opened = runtime.prepare_pane_command(
        node,
        &test_desk_caller(),
        &desk_context,
        crate::pane_command::PaneCommand::Open {
            command: "ls".into(),
            focus: false,
        },
    );
    assert_eq!(opened.err().as_deref(), Some("access_needs_agent"));
    let listed = runtime.mission_command(
        node,
        &test_desk_caller(),
        &desk_context,
        crate::missions::MissionCommand::List,
    );
    assert!(listed.is_ok(), "{listed:?}");
    let taken = runtime.mission_command(
        node,
        &test_desk_caller(),
        &desk_context,
        crate::missions::MissionCommand::Take {
            mission: "mission-1".into(),
            handover: None,
        },
    );
    assert_eq!(taken.err().as_deref(), Some("access_needs_agent"));
    let slept = runtime.agent_sleep_command(
        node,
        &test_desk_caller(),
        &desk_context,
        &fixture.ids["other"],
        None,
    );
    assert_eq!(slept.err().as_deref(), Some("desk_has_no_checkout"));
}

/// Desk cleans up worktrees without a checkout of its own: it reaches the
/// removal's own gate (which names a path Hide lists no worktree at), is
/// refused a `--force` no card stands behind, and is refused while it does
/// not run.
#[test]
fn desk_removes_a_worktree_through_the_removal_gate_but_never_forces_it() {
    let fixture = Fixture::start();
    let desk_context = crate::desk::desk_context(crate::node::TEST_NODE);
    let remove = |runtime: &mut Runtime, force: bool| {
        runtime.worktree_remove_command(
            crate::node::TEST_NODE,
            &test_desk_caller(),
            &desk_context,
            &crate::worktree_command::WorktreeRemove {
                path: "/nowhere/worktree".into(),
                delete_branch: false,
                force,
            },
            Some(&crate::worktree_command::WorktreesRead {
                device: None,
                at: 0,
                project: None,
            }),
        )
    };
    let mut runtime = fixture.runtime.lock().unwrap();
    assert_eq!(
        remove(&mut runtime, false).err().as_deref(),
        Some("desk_not_running")
    );
    runtime.open_test_desk();
    assert_eq!(
        remove(&mut runtime, true).err().as_deref(),
        Some("worktree_remove_desk_no_force")
    );
    let refused = remove(&mut runtime, false).unwrap_err();
    assert_ne!(refused, "agent_pane_required");
    assert_ne!(refused, "desk_has_no_checkout");
}

/// A Desk command is refused while Desk does not run, as every Desk command
/// is: the table judges no caller that has ended.
#[test]
fn desk_reads_nothing_while_its_process_is_not_running() {
    let fixture = Fixture::start();
    let desk_context = crate::desk::desk_context(crate::node::TEST_NODE);
    let mut runtime = fixture.runtime.lock().unwrap();
    let listed = runtime.mission_command(
        crate::node::TEST_NODE,
        &test_desk_caller(),
        &desk_context,
        crate::missions::MissionCommand::List,
    );
    assert_eq!(listed.err().as_deref(), Some("desk_not_running"));
}

/// B21, B22 outside letters: a bot reads panes and missions and types into
/// a pane, and opens no pane and conducts no mission.
#[test]
fn a_bot_reads_panes_and_missions_types_and_conducts_nothing() {
    let fixture = Fixture::start();
    let connection = crate::access::LOCAL.to_owned();
    let caller = access_caller_id(&connection, None);
    let context = crate::access::access_context(crate::node::TEST_NODE, &connection);
    let typing = || crate::pane_command::PaneCommand::Send {
        pane: "worker".into(),
        text: Some("hi".into()),
        keys: Vec::new(),
        enter: false,
        paste: false,
    };
    let mut runtime = fixture.runtime.lock().unwrap();
    let node = crate::node::TEST_NODE;
    assert!(
        runtime
            .prepare_pane_command(
                node,
                &caller,
                &context,
                crate::pane_command::PaneCommand::Read {
                    pane: "worker".into(),
                    lines: 10,
                },
            )
            .is_ok()
    );
    let listed = runtime.mission_command(
        node,
        &caller,
        &context,
        crate::missions::MissionCommand::List,
    );
    assert!(listed.is_ok(), "{listed:?}");
    assert!(
        runtime
            .prepare_pane_command(node, &caller, &context, typing())
            .is_ok()
    );
    assert_eq!(
        runtime
            .prepare_pane_command(
                node,
                &caller,
                &context,
                crate::pane_command::PaneCommand::Open {
                    command: "ls".into(),
                    focus: false,
                },
            )
            .err()
            .as_deref(),
        Some("access_needs_agent")
    );
    let created = runtime.mission_command(
        node,
        &caller,
        &context,
        crate::missions::MissionCommand::Create {
            title: "tool's".into(),
            scope: None,
            cap: None,
            github: None,
        },
    );
    assert_eq!(created.err().as_deref(), Some("access_needs_agent"));
}

/// A bot join counts once even after a lost answer.
#[test]
fn a_connection_is_counted_once_with_how_it_came_in_and_its_kind() {
    use crate::product_analytics::Event;
    let fixture = Fixture::start();
    let statistics = Arc::new(RecordedStatistics::default());
    fixture
        .runtime
        .lock()
        .unwrap()
        .install_product_analytics(statistics.clone());
    let bots = || {
        statistics
            .take()
            .into_iter()
            .filter(|event| matches!(event, Event::BotConnected))
            .collect::<Vec<_>>()
    };
    let mut guard = fixture.runtime.lock().unwrap();
    guard.set_desk_enabled(true);
    guard
        .access_call(Call::Invite {
            id: "00000000000000b2".into(),
            code: "EREREREREREREREREREREQ".into(),
            name: "hermes".into(),
            mode: Mode::Bot { bot: "hide".into() },
        })
        .0
        .unwrap();
    let join = || Call::Join {
        code: "EREREREREREREREREREREQ".into(),
        key_sha256: key_hash("6e2c0ffee6e2c0ffee6e2c0ffee6e2c0ffee6e2c0ffee6e2c0ffee6e2c0ffee6"),
        road: KeyRoad::Local,
        program: None,
    };
    guard.access_call(join()).0.unwrap();
    guard.access_call(join()).0.unwrap();
    drop(guard);
    assert_eq!(bots(), [Event::BotConnected]);
}

/// Every call a door makes for a key answers, on the road the key did not
/// join by, what it answers for a key that never joined: while the key
/// stands and after it ended (mission-159 D3).
#[test]
fn a_key_on_the_other_road_is_answered_as_an_unknown_key() {
    const SPENT: &str = "EREREREREREREREREREREQ";
    const LIVE: &str = "IiIiIiIiIiIiIiIiIiIiIg";
    let fixture = Fixture::start();
    let mut guard = fixture.runtime.lock().unwrap();
    guard.set_desk_enabled(true);
    let invite = |guard: &mut Runtime, id: &str, code: &str, name: &str| {
        guard
            .access_call(Call::Invite {
                id: id.into(),
                code: code.into(),
                name: name.into(),
                mode: Mode::Bot { bot: "hide".into() },
            })
            .0
            .unwrap();
    };
    invite(&mut guard, "00000000000000ff", LIVE, "waiting");
    let calls = |key: &str, road| {
        let (key_sha256, code) = (key_hash(key), SPENT.to_owned());
        [
            Call::Status {
                key_sha256: key_sha256.clone(),
                road,
            },
            Call::Prove {
                key_sha256: key_sha256.clone(),
                road,
            },
            Call::JoinStatus {
                code: code.clone(),
                key_sha256: key_sha256.clone(),
                road,
            },
            Call::JoinStatus {
                code: LIVE.into(),
                key_sha256: key_sha256.clone(),
                road,
            },
            Call::Join {
                code,
                key_sha256: key_sha256.clone(),
                road,
                program: None,
            },
            Call::Leave { key_sha256, road },
        ]
    };
    for (own, other, id, name) in [
        (KeyRoad::Local, KeyRoad::Relay, "00000000000000a1", "here"),
        (KeyRoad::Relay, KeyRoad::Local, "00000000000000a2", "away"),
    ] {
        invite(&mut guard, id, SPENT, name);
        let key_sha256 = key_hash(name);
        guard
            .access_call(Call::Join {
                code: SPENT.into(),
                key_sha256: key_sha256.clone(),
                road: own,
                program: None,
            })
            .0
            .unwrap();
        let prove = |guard: &mut Runtime| {
            guard
                .access_call(Call::Prove {
                    key_sha256: key_sha256.clone(),
                    road: own,
                })
                .0
        };
        for stands in [true, false] {
            if !stands {
                guard
                    .access_call(Call::Leave {
                        key_sha256: key_sha256.clone(),
                        road: own,
                    })
                    .0
                    .unwrap();
            }
            for (known, unknown) in calls(name, other).into_iter().zip(calls("never", other)) {
                let said = format!("{known:?}");
                assert_eq!(
                    guard.access_call(known),
                    guard.access_call(unknown),
                    "{said}"
                );
            }
            // Nothing the other road asked, its leave among it, moved it.
            assert_eq!(prove(&mut guard).is_ok(), stands, "{name}");
        }
    }
}

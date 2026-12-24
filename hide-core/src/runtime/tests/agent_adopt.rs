//! `hide agent adopt <id>`: taking over a live agent whose parent existed and
//! has ended with no agent after it (with-hide/hide#3719, #3720).

use super::*;
use crate::coordination::Command as AgentCommand;
use crate::delivery::worker::Worker;
use crate::delivery::{Actor, Command};
use crate::handle::ChangeNotifier;
use crate::runtime::delivery::tests::{authority, fixture, set_live};
use serde_json::{Value, json};

const PROJECT_A: &str = "/checkouts/fixture";
const PROJECT_B: &str = "/checkouts/other";

const PANES_A: [&str; 8] = [
    "old-lead",
    "away-parent",
    "new-lead",
    "child",
    "grandchild",
    "live-parent",
    "live-child",
    "root-agent",
];

const PANES_MISSION: [&str; 3] = ["conductor", "m-worker", "m-checker"];
const PANES_B: [&str; 2] = ["other-parent", "other-child"];
/// Agents the engine lists in no pane the catalog shows: away from their
/// pane, as an asleep or a closed agent is.
const PANES_AWAY: [&str; 4] = ["away-a", "away-b", "away-c", "away-d"];

struct AdoptFixture {
    runtime: Arc<Mutex<Runtime>>,
    fake: Fake,
    scope: String,
    _worker: Worker,
    _root: tempfile::TempDir,
}

impl AdoptFixture {
    fn start() -> Self {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(root.path());
        let all_panes: Vec<&str> = PANES_A
            .iter()
            .chain(PANES_MISSION.iter())
            .chain(PANES_B.iter())
            .chain(PANES_AWAY.iter())
            .copied()
            .collect();
        let native = |pane: &str| {
            json!({
                "pane_id": pane,
                "workspace_id": if PANES_B.contains(&pane) { "workspace-b" } else { "workspace" },
                "tab_id": "tab",
                "terminal_id": format!("terminal-{pane}"),
                "revision": 1,
                "focused": false,
                "agent_status": "idle",
                "agent": "codex",
                "agent_session": {
                    "source": "herdr:codex",
                    "agent": "codex",
                    "kind": "id",
                    "value": format!("{pane}-session")
                }
            })
        };
        let list: Vec<Value> = all_panes.iter().map(|pane| native(pane)).collect();
        let fake = FakeEngine::start(move |method, _| match method {
            "session" => reply(fake::session(json!({"agents": list}))),
            "report_pane_tokens" => reply(()),
            other => panic!("unexpected engine call {other}"),
        });
        let (worker, client) =
            Worker::store(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
        let scope = fake.scope().to_str().unwrap().to_owned();
        {
            let mut guard = runtime.lock().unwrap();
            guard.install_delivery_client(client);
            set_live(&mut guard, Some(&fake));
            let agents: Vec<Value> = all_panes
                .iter()
                .map(|pane| {
                    json!({
                        "id": pane,
                        "pane_id": pane,
                        "agent": "codex",
                        "agent_status": "idle",
                        "state_change_seq": 1,
                        "lineage_session": crate::engine::tokens::session_digest(
                            &format!("{pane}-session")
                        )
                    })
                })
                .collect();
            let payload = serde_json::from_value(json!({ "agents": agents })).unwrap();
            guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);

            // Project A has a primary checkout and a linked worktree checkout so
            // adopting across checkouts of the same project is exercised too.
            let mut ws_a = guard.snapshot.navigator.workspaces[0].clone();
            ws_a.path = PROJECT_A.into();
            let template_pane = ws_a.checkouts[0].tabs[0].panes[0].clone();
            let make_panes = |names: &[&str]| {
                names
                    .iter()
                    .map(|pane| {
                        let mut entry = template_pane.clone();
                        entry.id = (*pane).into();
                        entry
                    })
                    .collect::<Vec<_>>()
            };
            let primary_panes: Vec<&str> = PANES_A
                .iter()
                .filter(|pane| **pane != "child")
                .chain(PANES_MISSION.iter())
                .copied()
                .collect();
            ws_a.checkouts[0].path = PROJECT_A.into();
            ws_a.checkouts[0].tabs[0].panes = make_panes(&primary_panes);

            let mut wt_checkout = ws_a.checkouts[0].clone();
            wt_checkout.id = "checkout-wt".into();
            wt_checkout.path = format!("{PROJECT_A}-wt");
            wt_checkout.is_worktree = true;
            wt_checkout.tabs[0].id = Some("tab-wt".into());
            wt_checkout.tabs[0].panes = make_panes(&["child"]);
            ws_a.checkouts.push(wt_checkout);

            // Project B is a separate project on the same machine.
            let mut ws_b = guard.snapshot.navigator.workspaces[0].clone();
            ws_b.id = "workspace-b".into();
            ws_b.label = "other".into();
            ws_b.path = PROJECT_B.into();
            ws_b.checkouts[0].id = "checkout-b".into();
            ws_b.checkouts[0].path = PROJECT_B.into();
            ws_b.checkouts[0].tabs[0].id = Some("tab-b".into());
            ws_b.checkouts[0].tabs[0].panes = make_panes(&PANES_B);

            guard.snapshot.navigator.workspaces = vec![ws_a, ws_b];
        }
        Self {
            runtime,
            fake,
            scope,
            _worker: worker,
            _root: root,
        }
    }

    fn run(&self, pane: &str, command: Command) -> Result<Value, String> {
        let context = if PANES_B.contains(&pane) {
            crate::workspace_control::Context {
                device_id: crate::node::TEST_NODE.into(),
                workspace_id: "workspace-b".into(),
                checkout_id: "checkout-b".into(),
                checkout_path: PROJECT_B.into(),
            }
        } else if pane == "child" {
            crate::workspace_control::Context {
                device_id: crate::node::TEST_NODE.into(),
                workspace_id: "workspace".into(),
                checkout_id: "checkout-wt".into(),
                checkout_path: format!("{PROJECT_A}-wt"),
            }
        } else {
            authority(&Actor {
                pane_id: pane.into(),
                name: pane.into(),
                kind: "codex".into(),
                device_id: crate::node::TEST_NODE.into(),
                session: None,
            })
            .context
        };
        let prepared = self.runtime.lock().unwrap().prepare_delivery(
            crate::node::TEST_NODE,
            pane,
            &context,
            None,
            command,
        )?;
        prepared.run(Duration::from_secs(5))
    }

    fn register(&self, caller_pane: &str, target_pane: &str, parent: Option<&str>) -> String {
        self.register_in(caller_pane, target_pane, parent, None)
    }

    /// Registers `target_pane` as `caller_pane` asks, naming `project` as the
    /// checkout it runs in.
    fn register_in(
        &self,
        caller_pane: &str,
        target_pane: &str,
        parent: Option<&str>,
        project: Option<&str>,
    ) -> String {
        let value = self
            .run(
                caller_pane,
                Command::Agents {
                    command: AgentCommand::Register {
                        check: false,
                        machine: None,
                        host_scope: self.scope.clone(),
                        session: format!("{target_pane}-session"),
                        instance: format!("terminal-{target_pane}"),
                        name: target_pane.into(),
                        pane: target_pane.into(),
                        parent: parent.map(str::to_owned),
                        project: project.map(str::to_owned),
                    },
                },
            )
            .unwrap();
        value["id"].as_str().unwrap().to_owned()
    }
}

#[test]
fn an_adopted_orphan_reaches_its_new_parent_with_end_letters_and_reports() {
    let f = AdoptFixture::start();
    let old_lead = f.register("old-lead", "old-lead", None);
    let child = f.register("old-lead", "child", Some(&old_lead));
    // Old lead watches its child.
    let watch = f
        .run(
            "old-lead",
            Command::WatchStart {
                target: child.clone(),
                actor: None,
                observer: None,
            },
        )
        .unwrap();
    let watch_id = watch["id"].as_str().unwrap().to_owned();

    // End the old lead with no successor; child becomes an orphan.
    f.run(
        "old-lead",
        Command::Agents {
            command: AgentCommand::End {
                id: old_lead,
                actor: None,
                keep_pane: true,
            },
        },
    )
    .unwrap();

    // Another agent of the same project cannot end the orphan before adopting it.
    assert_eq!(
        f.run(
            "new-lead",
            Command::Agents {
                command: AgentCommand::End {
                    id: child.clone(),
                    actor: None,
                    keep_pane: true,
                },
            },
        )
        .unwrap_err(),
        "parent_authority_required"
    );

    // Unregistered `new-lead` adopts `child` (which sits in a worktree of the same project).
    let adopted = f
        .run(
            "new-lead",
            Command::Agents {
                command: AgentCommand::Adopt { id: child.clone() },
            },
        )
        .unwrap();
    let new_lead_id = adopted["parent"].as_str().unwrap().to_owned();
    assert_eq!(adopted["id"], child);
    assert_eq!(adopted["watch"]["id"], watch_id);
    assert_eq!(adopted["watch"]["parent"]["pane_id"], "new-lead");
    // Lineage tokens on the child's pane were updated for the new parent.
    assert!(
        f.fake
            .calls_of("report_pane_tokens")
            .iter()
            .any(|call| { call["pane"] == "child" && call["tokens"]["parent_pane"] == "new-lead" }),
        "adopt refreshes the child pane's lineage tokens for its new parent"
    );

    // Child sends an ordinary letter to `parent` -> reaches `new-lead`.
    let question = f
        .run(
            "child",
            Command::Send {
                target: "parent".into(),
                intent: "adopt-q-1".into(),
                body: "Need a review".into(),
                kind: "request".into(),
                now: false,
                force: false,
            },
        )
        .unwrap();
    assert_eq!(question["to"].as_str(), Some(new_lead_id.as_str()));
    assert_eq!(question["recipient"]["pane_id"], "new-lead");

    // Child sends a `report` letter to `parent` -> reaches `new-lead` and ends the transferred watch once acknowledged.
    let report = f
        .run(
            "child",
            Command::Send {
                target: "parent".into(),
                intent: "adopt-report-1".into(),
                body: "Done".into(),
                kind: "report".into(),
                now: false,
                force: false,
            },
        )
        .unwrap();
    let report_id = report["id"].as_str().unwrap().to_owned();
    assert_eq!(report["to"].as_str(), Some(new_lead_id.as_str()));

    let inbox = f.run("new-lead", Command::Inbox { bundle: true }).unwrap();
    let inbox_ids: Vec<&str> = inbox["letters"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["id"].as_str())
        .collect();
    assert!(inbox_ids.contains(&question["id"].as_str().unwrap()));
    assert!(inbox_ids.contains(&report_id.as_str()));

    f.run("new-lead", Command::Ack { id: report_id }).unwrap();
    let watches = f.run("new-lead", Command::WatchList).unwrap();
    assert!(
        watches.as_array().unwrap().is_empty(),
        "report acknowledged by the new parent closes the transferred watch"
    );

    // New parent can now end the adopted child.
    let ended = f
        .run(
            "new-lead",
            Command::Agents {
                command: AgentCommand::End {
                    id: child,
                    actor: None,
                    keep_pane: true,
                },
            },
        )
        .unwrap();
    assert_eq!(ended["runtime"], "ended");
}

#[test]
fn adopt_refuses_living_parentless_mission_other_project_and_ancestor_agents() {
    let f = AdoptFixture::start();

    // 1. Living parent (running).
    let live_parent = f.register("live-parent", "live-parent", None);
    let live_child = f.register("live-parent", "live-child", Some(&live_parent));
    assert_eq!(
        f.run(
            "new-lead",
            Command::Agents {
                command: AgentCommand::Adopt { id: live_child },
            },
        )
        .unwrap_err(),
        "adopt_parent_alive"
    );

    // 2. Operator's own root (never had a parent).
    let root_agent = f.register("root-agent", "root-agent", None);
    assert_eq!(
        f.run(
            "new-lead",
            Command::Agents {
                command: AgentCommand::Adopt { id: root_agent },
            },
        )
        .unwrap_err(),
        "adopt_no_parent"
    );

    // 3. Orphans working or checking a node of an open mission.
    let conductor_id = f.register("conductor", "conductor", None);
    let worker_id = f.register("conductor", "m-worker", Some(&conductor_id));
    let checker_id = f.register("conductor", "m-checker", Some(&conductor_id));
    {
        let mut guard = f.runtime.lock().unwrap();
        let conductor_actor = crate::runtime::delivery::tests::observed(&guard, "conductor").actor;
        let mission: crate::missions::Mission = serde_json::from_value(json!({
            "id": "mission-1",
            "title": "open mission",
            "project": PROJECT_A,
            "device_id": crate::node::TEST_NODE,
            "conductor": {"actor": conductor_actor, "agent_id": conductor_id},
            "status": "running",
            "scope": "pr",
            "cap": 4,
            "created_at_unix_ms": 1,
            "updated_at_unix_ms": 1,
            "nodes": [{
                "key": "fix",
                "title": "fix",
                "kind": "change",
                "status": "working",
                "agent_id": worker_id,
                "criteria": [{
                    "key": "review",
                    "kind": "review",
                    "checkers": [{"worker": {"agent": "codex"}, "agent_id": checker_id}]
                }]
            }]
        }))
        .unwrap();
        guard.missions.book.missions = vec![mission];
    }
    f.run(
        "conductor",
        Command::Agents {
            command: AgentCommand::End {
                id: conductor_id,
                actor: None,
                keep_pane: true,
            },
        },
    )
    .unwrap();
    assert_eq!(
        f.run(
            "new-lead",
            Command::Agents {
                command: AgentCommand::Adopt {
                    id: worker_id.clone()
                },
            },
        )
        .unwrap_err(),
        "adopt_mission_role"
    );
    assert_eq!(
        f.run(
            "new-lead",
            Command::Agents {
                command: AgentCommand::Adopt {
                    id: checker_id.clone()
                },
            },
        )
        .unwrap_err(),
        "adopt_mission_role"
    );
    // Once the mission closes, adopting that orphan succeeds.
    f.runtime.lock().unwrap().missions.book.missions[0].status =
        crate::missions::MissionStatus::Done;
    assert_eq!(
        f.run(
            "new-lead",
            Command::Agents {
                command: AgentCommand::Adopt { id: worker_id },
            },
        )
        .unwrap()["id"],
        f.runtime
            .lock()
            .unwrap()
            .delivery_state()
            .unwrap()
            .agents
            .iter()
            .find(|r| r.pane == "m-worker")
            .unwrap()
            .id
    );

    // 4. Orphan in another project.
    let other_parent = f.register("other-parent", "other-parent", None);
    let other_child = f.register("other-parent", "other-child", Some(&other_parent));
    f.run(
        "other-parent",
        Command::Agents {
            command: AgentCommand::End {
                id: other_parent,
                actor: None,
                keep_pane: true,
            },
        },
    )
    .unwrap();
    assert_eq!(
        f.run(
            "new-lead",
            Command::Agents {
                command: AgentCommand::Adopt { id: other_child },
            },
        )
        .unwrap_err(),
        "adopt_other_project"
    );

    // 5. Self or ancestor.
    let old_lead = f.register("old-lead", "old-lead", None);
    let child = f.register("old-lead", "child", Some(&old_lead));
    let _grandchild = f.register("child", "grandchild", Some(&child));
    f.run(
        "old-lead",
        Command::Agents {
            command: AgentCommand::End {
                id: old_lead,
                actor: None,
                keep_pane: true,
            },
        },
    )
    .unwrap();
    assert_eq!(
        f.run(
            "child",
            Command::Agents {
                command: AgentCommand::Adopt { id: child.clone() },
            },
        )
        .unwrap_err(),
        "adopt_self_or_ancestor"
    );
    assert_eq!(
        f.run(
            "grandchild",
            Command::Agents {
                command: AgentCommand::Adopt { id: child },
            },
        )
        .unwrap_err(),
        "adopt_self_or_ancestor"
    );
}

#[test]
fn an_agent_on_a_connected_device_adopts_an_orphan_of_its_project_there() {
    let root = tempfile::tempdir().unwrap();
    let (runtime, _, _, path) = fixture(root.path());
    let device = "mini";
    let repo = "/srv/repo";
    let panes = ["d-old", "d-new", "d-child"];
    let native = |pane: &str| {
        json!({
            "pane_id": pane,
            "workspace_id": "dw1",
            "tab_id": "dt1",
            "terminal_id": format!("terminal-{pane}"),
            "revision": 1,
            "focused": false,
            "agent_status": "idle",
            "agent": "codex",
            "agent_session": {
                "source": "herdr:codex",
                "agent": "codex",
                "kind": "id",
                "value": format!("{pane}-session")
            }
        })
    };
    let list: Vec<Value> = panes.iter().map(|pane| native(pane)).collect();
    let fake = FakeEngine::start(move |method, _| match method {
        "session" => reply(fake::session(json!({"agents": list}))),
        "report_pane_tokens" => reply(()),
        other => panic!("unexpected engine call {other}"),
    });
    let (worker, client) =
        Worker::store(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
    {
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client);
        guard
            .snapshot
            .ui_state
            .device_registrations
            .push(crate::model::DeviceRegistration {
                id: device.to_owned(),
                label: device.to_owned(),
                origin: crate::model::LinkOrigin::Dialed {
                    ssh_alias: device.to_owned(),
                    naming: crate::model::DeviceNaming::Named,
                },
                host_consent: None,
            });
        guard
            .device_machine_ids
            .insert(device.to_owned(), "machine-mini".to_owned());
        guard.install_remote_control(RemoteControlContext::new(
            device,
            fake.engine(),
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
        ));
        let mut ws = guard.snapshot.navigator.workspaces[0].clone();
        ws.id = "remote:mini:ws:dw1".into();
        ws.device_id = device.to_owned();
        ws.path = repo.to_owned();
        ws.checkouts[0].id = "remote:mini:co:dc1".into();
        ws.checkouts[0].path = repo.to_owned();
        let template = ws.checkouts[0].tabs[0].panes[0].clone();
        ws.checkouts[0].tabs[0].panes = panes
            .iter()
            .map(|pane| {
                let mut entry = template.clone();
                entry.id = format!("remote:{device}:pane:{pane}");
                entry
            })
            .collect();
        guard.snapshot.status.remote.push(RemoteStatusSnapshot {
            target_id: device.to_owned(),
            state: "connected".to_owned(),
            message: None,
            session: Some(RemoteSessionSnapshot {
                workspaces: vec![ws],
                agents: Vec::new(),
                active_tab_ids: Default::default(),
                focused_workspace_id: None,
                focused_checkout_id: None,
                focused_tab_id: None,
                focused_pane_id: None,
                pane_layouts: Vec::new(),
                pane_hook_tokens: Default::default(),
                issue_tokens: Default::default(),
                issue_links: Default::default(),
            }),
            files: RemoteFileListSnapshot::idle(),
            catalog: Default::default(),
            unreachable_since_unix_ms: None,
        });
        let agents: Vec<Value> = panes
            .iter()
            .map(|pane| {
                json!({
                    "id": pane,
                    "pane_id": pane,
                    "agent": "codex",
                    "agent_status": "idle",
                    "state_change_seq": 1,
                    "lineage_session": crate::engine::tokens::session_digest(
                        &format!("{pane}-session")
                    )
                })
            })
            .collect();
        let payload = serde_json::from_value(json!({ "agents": agents })).unwrap();
        guard.observe_delivery_laid(device, &payload, None, None);
    }
    let ctx = crate::workspace_control::Context {
        device_id: device.into(),
        workspace_id: "remote:mini:ws:dw1".into(),
        checkout_id: "remote:mini:co:dc1".into(),
        checkout_path: repo.into(),
    };
    let run_on = |pane: &str, command: Command| -> Result<Value, String> {
        let prepared = runtime.lock().unwrap().prepare_delivery(
            device,
            &format!("remote:{device}:pane:{pane}"),
            &ctx,
            None,
            command,
        )?;
        prepared.run(Duration::from_secs(5))
    };
    let d_old = run_on(
        "d-old",
        Command::Agents {
            command: AgentCommand::Register {
                check: false,
                machine: Some(device.into()),
                host_scope: device.into(),
                session: "d-old-session".into(),
                instance: "terminal-d-old".into(),
                name: "d-old".into(),
                pane: "d-old".into(),
                parent: None,
                project: None,
            },
        },
    )
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let d_child = run_on(
        "d-old",
        Command::Agents {
            command: AgentCommand::Register {
                check: false,
                machine: Some(device.into()),
                host_scope: device.into(),
                session: "d-child-session".into(),
                instance: "terminal-d-child".into(),
                name: "d-child".into(),
                pane: "d-child".into(),
                parent: Some(d_old.clone()),
                project: None,
            },
        },
    )
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    run_on(
        "d-old",
        Command::Agents {
            command: AgentCommand::End {
                id: d_old,
                actor: None,
                keep_pane: true,
            },
        },
    )
    .unwrap();

    let adopted = run_on(
        "d-new",
        Command::Agents {
            command: AgentCommand::Adopt {
                id: d_child.clone(),
            },
        },
    )
    .unwrap();
    assert_eq!(adopted["id"], d_child);
    assert!(adopted["parent"].is_string());

    let ended = run_on(
        "d-new",
        Command::Agents {
            command: AgentCommand::End {
                id: d_child,
                actor: None,
                keep_pane: true,
            },
        },
    )
    .unwrap();
    assert_eq!(ended["runtime"], "ended");
    drop(worker);
}

/// The project of an orphan away from its pane is the catalog Project holding
/// the checkout it was registered in, else the one its pane was in before a
/// sleep took it; both sides of an adopt are keyed by the catalog's Project,
/// even where the worktree catalog names the repository by another root.
#[test]
fn an_orphan_away_from_its_pane_belongs_to_the_project_it_was_started_or_slept_in() {
    let f = AdoptFixture::start();
    let parent = f.register("away-parent", "away-parent", None);
    let worktree = format!("{PROJECT_A}-wt");
    let in_a = f.register_in("away-parent", "away-a", Some(&parent), Some(&worktree));
    let in_b = f.register_in("away-parent", "away-b", Some(&parent), Some(PROJECT_B));
    let slept = f.register("away-parent", "away-c", Some(&parent));
    let nowhere = f.register("away-parent", "away-d", Some(&parent));
    {
        let mut guard = f.runtime.lock().unwrap();
        // The repository's own root is not the folder registered as the
        // Project, as for a Project registered below its repository's root.
        guard.worktree_catalog.projects = vec![crate::model::ProjectWorktreesSnapshot {
            root_path: "/repositories/fixture".into(),
            worktrees: vec![crate::model::WorktreeSnapshot {
                path: worktree.clone(),
                ..Default::default()
            }],
            ..Default::default()
        }];
        let held = crate::runtime::delivery::tests::observed(&guard, "away-c").actor;
        let record: crate::agent_sleep::DormantRecord = serde_json::from_value(json!({
            "phase": "sleeping",
            "revision": 1,
            "node_id": crate::node::TEST_NODE,
            "connection_generation": 1,
            "old_pane_id": "away-c",
            "old_state_change_seq": 1,
            "kind": "codex",
            "native_session_id": "away-c-session",
            "label_owner": "away-c",
            "identity_label": "away-c",
            "cwd": PROJECT_A,
            "context": {
                "workspace_id": "workspace",
                "workspace_label": "fixture",
                "workspace_ids_before_close": [],
                "tab_ids_before_close": [],
                "pane_ids_before_close": [],
                "checkout_id": "checkout",
                "checkout_path": PROJECT_A,
                "tab_id": "tab",
                "tab_label": "tab",
                "tab_index": 0,
                "agent_area": null
            },
            "since_unix_ms": 1,
            "registration": {"id": slept, "actor": held}
        }))
        .unwrap();
        guard
            .snapshot
            .ui_state
            .agent_sleep
            .dormant
            .insert(crate::agent_sleep::SleepId::new().unwrap(), record);
    }
    f.run(
        "away-parent",
        Command::Agents {
            command: AgentCommand::End {
                id: parent,
                actor: None,
                keep_pane: true,
            },
        },
    )
    .unwrap();
    let adopt = |id: &str| {
        f.run(
            "new-lead",
            Command::Agents {
                command: AgentCommand::Adopt { id: id.into() },
            },
        )
    };
    assert_eq!(adopt(&in_a).unwrap()["id"], in_a);
    assert_eq!(adopt(&in_b).unwrap_err(), "adopt_other_project");
    assert_eq!(adopt(&slept).unwrap()["id"], slept);
    assert_eq!(adopt(&nowhere).unwrap_err(), "adopt_other_project");
}

//! `hide agent spawn --beside` (PRD agent-beside-and-session-guide B1, B7-B13):
//! the child's pane is split right of the caller's, in the caller's own
//! checkout on the caller's own device, and nothing is created for a spawn
//! that cannot be placed there.
//!
//! The same callers work in a plain folder (their project rows read no
//! Git repository), so a spawn with neither `--repo` nor `--branch` starts
//! its child in that folder itself (with-hide/hide#2479), in a tab of the
//! folder's owner or beside its caller.
//!
//! The caller is an agent on a connected device, so the spawn runs every
//! step against that device's engine (B13); this machine has none, so a
//! step that reached the wrong machine fails the spawn instead of passing.

use super::*;
use crate::coordination::{AgentRecord, Command};
use crate::delivery::{Actor, ledger, store, worker::Worker};
use crate::device_catalog::Fact;
use crate::handle::ChangeNotifier;
use crate::node_access::{LinkAnswer, LinkError, NodeLink};
use hide_node_link::protocol::Call;
use serde_json::{Value, json};

const DEVICE: &str = "mini";
const CHECKOUT: &str = "/srv/repo.worktrees/topic";
const CALLER: &str = "w2:p0";

/// The device's node: its panes start the engine's own shell. It reads
/// each folder as there, or as `folders` says in turn, the last one
/// standing.
#[derive(Default)]
struct Node {
    folders: Arc<Mutex<std::collections::VecDeque<bool>>>,
}

impl NodeLink for Node {
    fn call(&self, call: Call, _timeout: Duration) -> Result<LinkAnswer, LinkError> {
        Ok(LinkAnswer::Parsed(match call {
            Call::ShellIntegration => {
                json!({"command": ["/bin/sh"], "readiness": "plain", "env": {}})
            }
            Call::Registrable {
                path,
                confirmed_outside_home: None,
            } => match path.as_str() {
                "/somewhere/else" => {
                    return Err(LinkError::Refused(hide_node_link::HostError::new(
                        hide_node_link::ErrorCode::NotFound,
                        "no such folder",
                    )));
                }
                "/home/me" => {
                    return Err(LinkError::Refused(
                        hide_node_link::HostError::home_needs_confirmation("home"),
                    ));
                }
                "C:/ci-runner" => {
                    return Err(LinkError::Refused(
                        hide_node_link::HostError::needs_confirmation(None, "outside home"),
                    ));
                }
                "/home/me/link" => {
                    return Err(LinkError::Refused(hide_node_link::HostError::new(
                        hide_node_link::ErrorCode::OutsideRoot,
                        "link out of home",
                    )));
                }
                "/home/me/repo/src" => json!({"root": "/home/me/repo", "is_git": true}),
                _ => json!({"root": path, "is_git": false}),
            },
            Call::Directory { path } => {
                let mut folders = self.folders.lock().unwrap();
                let there = match folders.len() {
                    0 | 1 => folders.front().copied(),
                    _ => folders.pop_front(),
                };
                json!(there.unwrap_or(true).then_some(path))
            }
            // Asked before every start: the program takes its arguments.
            Call::AgentInstalled { .. } => json!("program"),
            // A start with a profile: the profile `p-<name>` runs in the
            // account folder `/accounts/p-<name>`, at version 1.
            Call::ProfileLaunch { profile, .. } => {
                serde_json::to_value(hide_node_link::profiles::ProfileLaunch::Ready(
                    hide_node_link::profiles::ProfileStart {
                        name: profile.0.trim_start_matches("p-").to_owned(),
                        account: hide_agent_adapter::AccountKey::Folder(format!(
                            "/accounts/{}",
                            profile.0
                        )),
                        version: 1,
                        env: Vec::new(),
                        program: None,
                        exec: "/opt/hide/hide".to_owned(),
                    },
                ))
                .unwrap()
            }
            Call::Project { .. } | Call::Worktrees { .. } => {
                return Err(LinkError::NotConnected(
                    "this node answers only the spawn's reads".to_owned(),
                ));
            }
            // Where a branch a spawn makes starts: the repository is on
            // `main` and has no fetched `origin/main`, so the start is left
            // to the engine.
            Call::Git {
                command: hide_node_link::git::GitCommand::CurrentBranch,
                ..
            } => json!("main"),
            Call::Git {
                command: hide_node_link::git::GitCommand::RefCommit { .. },
                ..
            } => {
                return Err(LinkError::Refused(hide_node_link::HostError::new(
                    hide_node_link::ErrorCode::NotFound,
                    "no such ref",
                )));
            }
            // Whether a spawn's folder is a linked worktree, as Git reads
            // it: one under `/srv/repo.worktrees/` is, the repository's own
            // folder and the local fixture are main checkouts.
            Call::Repository { path } => match path.strip_prefix("/srv/repo.worktrees/") {
                Some(name) => json!({"root": path,
                    "git_dir": format!("/srv/repo/.git/worktrees/{name}"),
                    "common_dir": "/srv/repo/.git"}),
                None if path.trim_end_matches('/') == "/srv/repo" => json!({"root": "/srv/repo",
                    "git_dir": "/srv/repo/.git", "common_dir": "/srv/repo/.git"}),
                None if path == LOCAL_CHECKOUT => json!({"root": path,
                    "git_dir": format!("{LOCAL_CHECKOUT}/.git"),
                    "common_dir": format!("{LOCAL_CHECKOUT}/.git")}),
                None => Value::Null,
            },
            // Codex's trust of the worktree a spawn made.
            Call::AgentTrust { trusted: true, .. } => Value::Null,
            other => panic!("unexpected call {other:?}"),
        }))
    }
}

/// What the device's engine holds: its panes with their labels, whether the
/// agent was started, and the refusals the next calls meet.
#[derive(Default)]
struct Device {
    /// The caller's pane and the checkout it works in.
    caller: String,
    checkout: String,
    panes: Vec<(String, Option<String>)>,
    started: bool,
    late_session: bool,
    split_refused: bool,
    /// Whether the engine refuses to label the split.
    rename_refused: bool,
    /// Whether the caller's worktree is no longer listed.
    worktree_gone: bool,
    /// Whether the branch a spawn asks for has no worktree yet, so the
    /// spawn makes it.
    unmade: bool,
    /// How many more terminal reads fail, as a reply lost on the way.
    lost_reads: usize,
    /// The workspaces carrying an owner mark, as the engine lists them.
    owners: Vec<(String, Option<String>)>,
    /// Each tab the engine launched: its workspace and folder.
    launched: Vec<(String, String)>,
    launched_label: Option<String>,
    /// What the engine says of the started agent each time it is asked
    /// whether it takes input (`delivery_agent`), in turn, the last one
    /// standing; with none, [`child_row`], ready.
    reads: std::collections::VecDeque<Value>,
}

fn device_engine(device: Arc<Mutex<Device>>) -> Fake {
    FakeEngine::start(move |method, params| {
        let mut device = device.lock().unwrap();
        let checkout = device.checkout.clone();
        match method {
            "worktree_path" if device.worktree_gone => {
                refused("internal_error", "the repository is gone")
            }
            "worktree_path" if device.unmade => reply(None::<String>),
            // The engine opens the worktree it makes in a workspace of its
            // own, whose first tab the spawn replaces with its launch.
            "create_worktree" => reply(crate::engine::CreatedWorktree {
                tab_label: "repo".into(),
                workspace_id: "w3".into(),
                tab_id: "w3:t1".into(),
                pane_id: "w3:p0".into(),
                path: format!("/srv/{}", params["branch"].as_str().unwrap()),
                branch: params["branch"].as_str().map(str::to_owned),
            }),
            // Another branch is another checkout of the repository.
            "worktree_path" if params["branch"] != "topic" => {
                reply(Some(format!("/srv/{}", params["branch"].as_str().unwrap())))
            }
            "worktree_path" => reply(Some(checkout)),
            "session" => reply(fake::session(json!({
                "tabs": device.launched_label.iter().map(|label| json!({
                    "tab_id":"w2:t2", "workspace_id":"w2", "label":label
                })).collect::<Vec<_>>(),
                "panes": device.panes.iter().map(|(pane, label)| json!({
                    "pane_id": pane, "workspace_id": "w2", "tab_id": if pane=="w2:p1" && device.launched_label.is_some() { "w2:t2" } else { "w2:t1" },
                    "terminal_id": format!("terminal-{pane}"),
                    "agent_status": "idle", "cwd": checkout,
                    "label": label})).collect::<Vec<_>>(),
                "agents": if device.started && !device.late_session { vec![child_row()] } else { Vec::new() }
            }))),
            "split_beside" if device.split_refused => {
                refused("pane_not_found", "pane w2:p0 not found")
            }
            "split_beside" => {
                assert_eq!(params["parent"], device.caller.as_str());
                assert_eq!(params["cwd"], checkout.as_str());
                device.panes.push(("w2:p1".into(), None));
                reply("w2:p1".to_owned())
            }
            // A child in a tab of its own opens in the caller's checkout,
            // whose workspace is open already.
            "open_worktree" => reply(crate::engine::OpenedWorktree {
                tab_label: "repo".into(),
                workspace_id: "w2".into(),
                label: "topic".into(),
                tab_id: "w2:t1".into(),
                pane_id: device.caller.clone(),
                already_open: true,
            }),
            "launch_tab" | "create_tab" => {
                if method == "launch_tab" {
                    let workspace = params["workspace"].as_str().unwrap().to_owned();
                    let cwd = params["cwd"].as_str().unwrap().to_owned();
                    device.launched.push((workspace, cwd));
                    device.launched_label = params["label"].as_str().map(str::to_owned);
                }
                device.panes.push(("w2:p1".into(), None));
                reply(("w2:t2".to_owned(), "w2:p1".to_owned()))
            }
            "rename_pane" if device.rename_refused => refused("pane_not_found", "the pane is gone"),
            "rename_pane" => {
                let pane = params["pane"].as_str().unwrap();
                let entry = device.panes.iter_mut().find(|(id, _)| id == pane).unwrap();
                entry.1 = params["label"].as_str().map(str::to_owned);
                reply(())
            }
            "pane_terminal" if device.lost_reads > 0 => {
                device.lost_reads -= 1;
                unanswered("the reply was lost")
            }
            "pane_terminal" => reply(format!("terminal-{}", params["pane"].as_str().unwrap())),
            "pane_processes" => reply(fake::processes(&json!({
                "shell_pid": 4100, "foreground_process_group_id": 4100,
                "foreground_processes": [{"pid": 4100, "name": "zsh"}]}))),
            "start_agent" => {
                device.started = true;
                reply(crate::engine::StartedAgent {
                    pane_id: "w2:p1".into(),
                    terminal_id: Some("terminal-w2:p1".into()),
                })
            }
            "delivery_agent" if !device.started => refused("agent_not_found", "no such agent"),
            "delivery_agent" => {
                let row = match device.reads.len() {
                    0 | 1 => device.reads.front().cloned(),
                    _ => device.reads.pop_front(),
                };
                reply(fake::delivery_agent(&row.unwrap_or_else(child_row)))
            }
            "report_pane_tokens" => reply(()),
            "workspace_tokens" => reply(device.owners.clone()),
            "close_pane" => {
                device.panes.retain(|(pane, _)| *pane != params["pane"]);
                reply(())
            }
            other => panic!("unexpected {other}"),
        }
    })
}

pub(super) fn child_row() -> Value {
    json!({"pane_id": "w2:p1", "workspace_id": "w2", "tab_id": "w2:t1",
        "terminal_id": "terminal-w2:p1", "revision": 1, "focused": false,
        "agent_status": "idle", "agent": "codex", "name": "worker",
        "agent_session": {"source": "herdr:codex", "agent": "codex", "kind": "id",
            "value": "beside-child-session"}})
}

pub(super) struct Spawner {
    /// The checkout the caller works in.
    checkout: &'static str,
    _turn: std::sync::MutexGuard<'static, ()>,
    _root: tempfile::TempDir,
    pub(super) runtime: Arc<Mutex<Runtime>>,
    pub(super) actor: Actor,
    device: Arc<Mutex<Device>>,
    fake: Fake,
    path: PathBuf,
    _worker: Worker,
    pub(super) client: crate::delivery::worker::Client,
    /// How the machine's node reads the spawn's folder, in turn.
    folders: Arc<Mutex<std::collections::VecDeque<bool>>>,
}

/// A registered caller agent in pane `w2:p0` of the connected device `mini`,
/// working in `CHECKOUT`.
fn spawner() -> Spawner {
    let turn = crate::coordination::SPAWN_TURN
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let (runtime, _, _, path) = crate::runtime::delivery::tests::fixture(root.path());
    let folders = Arc::default();
    let actor = Actor {
        pane_id: format!("remote:{DEVICE}:pane:{CALLER}"),
        name: "lead".into(),
        kind: "codex".into(),
        device_id: DEVICE.into(),
        session: crate::engine::tokens::session_digest("native-lead"),
    };
    let device = Arc::new(Mutex::new(Device {
        caller: CALLER.into(),
        checkout: CHECKOUT.into(),
        panes: vec![(CALLER.into(), None)],
        ..Default::default()
    }));
    let fake = device_engine(device.clone());
    {
        let mut guard = runtime.lock().unwrap();
        guard
            .snapshot
            .ui_state
            .device_registrations
            .push(crate::model::DeviceRegistration {
                id: DEVICE.to_owned(),
                label: DEVICE.to_owned(),
                origin: crate::model::LinkOrigin::Dialed {
                    ssh_alias: DEVICE.to_owned(),
                    naming: crate::model::DeviceNaming::Named,
                },
                host_consent: None,
            });
        guard.snapshot.status.remote.push(RemoteStatusSnapshot {
            target_id: DEVICE.to_owned(),
            state: "connected".to_owned(),
            message: None,
            session: None,
            files: RemoteFileListSnapshot::idle(),
            catalog: Default::default(),
            unreachable_since_unix_ms: None,
        });
        guard
            .device_machine_ids
            .insert(DEVICE.to_owned(), "machine-mini".to_owned());
        guard.ingest_kit_report(
            DEVICE,
            &hide_kit::KitReport {
                codex_daemon: Some(true),
                ..Default::default()
            },
        );
        guard.device_hosts.insert(
            DEVICE.to_owned(),
            hosts::DeviceHost::new(
                hosts::HostPhase::Ready {
                    host: Arc::new(Node {
                        folders: Arc::clone(&folders),
                    }),
                    platform: "macos aarch64".to_owned(),
                    helper_path: Some("/fake/hided".to_owned()),
                    windows_drives: None,
                },
                1,
            ),
        );
        guard.install_remote_control(RemoteControlContext::new(
            DEVICE,
            fake.engine(),
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
        ));
    }
    // The device's pass that shows the caller in its checkout, and the agent
    // observed there, which is what the caller's authority is checked against.
    {
        let caller = actor.pane_id.clone();
        let mut device_checkout = checkout(
            "remote:mini:workspace:w2",
            "remote:mini:checkout:w2",
            CHECKOUT,
            Some(pane(&caller, CHECKOUT)),
        );
        device_checkout.tabs[0].id = Some("remote:mini:tab:w2:t1".to_owned());
        let mut device_workspace = workspace(
            "remote:mini:workspace:w2",
            "repo",
            CHECKOUT,
            vec![device_checkout],
        );
        device_workspace.remote_target_id = Some(DEVICE.to_owned());
        device_workspace.device_id = DEVICE.to_owned();
        let payload: crate::sidebar::SessionSnapshotPayload =
            serde_json::from_value(json!({"agents": [{
                "pane_id": caller, "agent": "codex", "name": "lead", "agent_status": "working",
                "state_change_seq": 1, "cwd": CHECKOUT, "lineage_session": actor.session,
            }]}))
            .unwrap();
        let session = RemoteSessionSnapshot {
            workspaces: vec![device_workspace],
            agents: project_agents(payload.clone()).agents,
            active_tab_ids: Default::default(),
            focused_workspace_id: None,
            focused_checkout_id: None,
            focused_tab_id: None,
            focused_pane_id: None,
            pane_layouts: Vec::new(),
            pane_hook_tokens: Default::default(),
            issue_tokens: Default::default(),
            issue_links: Default::default(),
        };
        let mut guard = runtime.lock().unwrap();
        guard.ingest_remote_session(DEVICE, Ok(session));
        // The device's engine names its own panes.
        let observed: crate::sidebar::SessionSnapshotPayload =
            serde_json::from_value(json!({"agents": [{
                "id": "lead", "pane_id": CALLER, "agent": "codex", "agent_status": "working",
                "state_change_seq": 1, "lineage_session": actor.session,
            }]}))
            .unwrap();
        guard.observe_delivery_laid(DEVICE, &observed, None, None);
    }
    let mut state = ledger::Ledger::default();
    crate::coordination::apply(
        &mut state,
        &actor,
        &crate::coordination::Mutation::Register {
            record: AgentRecord {
                id: String::new(),
                name: Some("lead".into()),
                machine: DEVICE.into(),
                host_scope: DEVICE.into(),
                native_machine: "machine-mini".into(),
                session: "native-lead".into(),
                instance: CALLER.into(),
                pane: CALLER.into(),
                parent: None,
                origin: None,
                project: Some(CHECKOUT.into()),
                actor: actor.clone(),
                ended: false,
                ended_explicitly: false,
                terminal_id: None,
                forked: false,
                successor: None,
                end: None,
                said_at: None,
                child_turn: None,
            },
            check: false,
        },
        1,
    )
    .unwrap();
    store::save(&path, &state).unwrap();
    runtime
        .lock()
        .unwrap()
        .publish_delivery(Arc::new(store::load(&path).unwrap()), false);
    let (worker, client) = Worker::spawn(
        Arc::downgrade(&runtime),
        ChangeNotifier::noop(),
        path.clone(),
    )
    .unwrap();
    Spawner {
        checkout: CHECKOUT,
        _turn: turn,
        _root: root,
        runtime,
        actor,
        device,
        fake,
        path,
        _worker: worker,
        client,
        folders,
    }
}

/// Where a spawn asks for its child: which machine, branch and folder,
/// whether beside its caller, and the brief it starts on.
pub(super) struct Ask<'a> {
    pub(super) parent: Option<&'a str>,
    pub(super) beside: bool,
    pub(super) machine: Option<&'a str>,
    pub(super) branch: &'a str,
    pub(super) path: Option<&'a str>,
    pub(super) brief: Option<&'a str>,
    pub(super) group: Option<&'a str>,
}

pub(super) const BESIDE: Ask<'static> = Ask {
    parent: None,
    beside: true,
    machine: None,
    branch: "topic",
    path: None,
    brief: None,
    group: None,
};

impl Spawner {
    pub(super) fn spawn(&self, intent: &str, ask: Ask<'_>) -> Result<Value, String> {
        let context = self
            .runtime
            .lock()
            .unwrap()
            .workspace_control_query(
                &self.actor.device_id,
                &self.actor.pane_id,
                crate::workspace_control::Query::Info,
            )
            .expect("the caller's checkout")
            .context;
        assert_eq!(context.checkout_path, self.checkout);
        let authority = crate::delivery::worker::Authority {
            caller: self.actor.pane_id.clone(),
            context,
            also_reads: Vec::new(),
            proven: crate::delivery::worker::Proven::Now,
            registers: Vec::new(),
            written: None,
        };
        crate::coordination::run(
            self.client.clone(),
            authority,
            self.actor.clone(),
            Command::Spawn {
                pick: None,
                mission: None,
                plan_node: None,
                plan: None,
                parent: ask.parent.map(str::to_owned),
                machine: ask.machine.map(str::to_owned),
                name: "worker".into(),
                intent: intent.into(),
                kind: "codex".into(),
                repo: Some("/srv/repo".into()),
                branch: Some(ask.branch.into()),
                path: ask.path.map(str::to_owned),
                args: Vec::new(),
                launch: Default::default(),
                task: None,
                brief: ask.brief.map(str::to_owned),
                beside: ask.beside,
                group: ask.group.map(str::to_owned),
                profile: None,
            },
        )
    }

    pub(super) fn ledger(&self) -> ledger::Ledger {
        store::load(&self.path).unwrap()
    }

    /// What the engine says of the started agent from now on
    /// ([`Device::reads`]).
    pub(super) fn reads(&self, rows: impl IntoIterator<Item = Value>) {
        self.device.lock().unwrap().reads = rows.into_iter().collect();
    }

    pub(super) fn count(&self, method: &str) -> usize {
        self.fake
            .methods()
            .iter()
            .filter(|seen| **seen == method)
            .count()
    }
}

/// B1, B3, B13: the child is split right of the caller in the caller's tab,
/// on the caller's device, without focus, and is the operator's root with
/// the caller as its origin.
#[test]
fn a_beside_spawn_splits_the_callers_pane_for_the_child() {
    let spawner = spawner();
    let child = spawner.spawn("one", BESIDE).unwrap();
    assert_eq!(child["pane"], "w2:p1");
    assert_eq!(child["parent"], Value::Null);
    assert_eq!(child["origin"], "agent-1");
    assert_eq!(child["project"], CHECKOUT);
    assert_eq!(spawner.count("split_beside"), 1);
    assert_eq!(spawner.count("create_tab"), 0);
    assert_eq!(spawner.count("create_worktree"), 0);
    let record = &spawner.ledger().spawns[0];
    assert!(record.beside);
    assert_eq!(record.pane.as_deref(), Some("w2:p1"));
    assert_eq!(record.path.as_deref(), Some(CHECKOUT));
}

/// B11: an attempt cut off after its split reached the engine finds the split it
/// made on the next run, and no second pane is made. The engine named the
/// split on the record before the cut (`Mutation::Place`), and the record's
/// place is whole only once the next run recorded it (with-hide/hide#3174).
#[test]
fn a_beside_spawn_asked_again_after_an_interruption_makes_one_pane() {
    let spawner = spawner();
    spawner.device.lock().unwrap().lost_reads = 1;
    spawner
        .spawn("again", BESIDE)
        .expect_err("the pane's terminal was not read");
    let left = &spawner.ledger().spawns[0];
    assert_eq!(
        (left.pane.as_deref(), left.path.as_deref()),
        (Some("w2:p1"), None)
    );
    let child = spawner.spawn("again", BESIDE).unwrap();
    assert_eq!(child["pane"], "w2:p1");
    assert_eq!(spawner.count("split_beside"), 1);
    assert_eq!(spawner.device.lock().unwrap().panes.len(), 2);
    // Running it once more answers the same agent.
    assert_eq!(spawner.spawn("again", BESIDE).unwrap()["id"], child["id"]);
    assert_eq!(spawner.count("split_beside"), 1);
}

/// B7, B8: a beside spawn whose child would work in another worktree or
/// branch, another folder or on another device is refused before anything
/// is reserved or created.
#[test]
fn a_beside_spawn_outside_the_callers_checkout_creates_nothing() {
    let spawner = spawner();
    for (ask, refusal) in [
        (
            Ask {
                branch: "other",
                ..BESIDE
            },
            "beside_other_checkout",
        ),
        (
            Ask {
                path: Some("/srv/elsewhere"),
                ..BESIDE
            },
            "beside_other_checkout",
        ),
        (
            Ask {
                machine: Some("studio"),
                ..BESIDE
            },
            "beside_other_machine",
        ),
    ] {
        assert_eq!(spawner.spawn("elsewhere", ask), Err(refusal.to_owned()));
    }
    assert!(spawner.ledger().spawns.is_empty());
    for method in [
        "split_beside",
        "create_worktree",
        "create_tab",
        "start_agent",
    ] {
        assert_eq!(spawner.count(method), 0, "{method}");
    }
}

/// An agent opened beside its caller is the operator's to watch, so a spawn
/// that asks for both a parent and `--beside` is refused before anything is
/// registered, reserved or created, whichever parent it names.
#[test]
fn a_beside_spawn_with_a_parent_creates_nothing() {
    let spawner = spawner();
    for parent in ["here", "agent-1"] {
        assert_eq!(
            spawner.spawn(
                "supervised",
                Ask {
                    parent: Some(parent),
                    ..BESIDE
                }
            ),
            Err("beside_with_parent".to_owned())
        );
    }
    assert!(spawner.ledger().spawns.is_empty());
    for method in ["split_beside", "create_tab", "start_agent"] {
        assert_eq!(spawner.count(method), 0, "{method}");
    }
}

/// A group holds the operator's own tabs, so `--group` beside `--beside` or
/// `--parent`, and a name no group can take, are refused before anything is
/// registered, reserved or created (with-hide/hide#4265).
#[test]
fn a_group_spawn_that_cannot_hold_creates_nothing() {
    let spawner = spawner();
    for (ask, refusal) in [
        (
            Ask {
                group: Some("commander"),
                ..BESIDE
            },
            "group_with_beside",
        ),
        (
            Ask {
                beside: false,
                parent: Some("here"),
                group: Some("commander"),
                ..BESIDE
            },
            "group_with_parent",
        ),
        (
            Ask {
                beside: false,
                group: Some("two\nlines"),
                ..BESIDE
            },
            "invalid_group_name",
        ),
        (
            Ask {
                beside: false,
                group: Some("   "),
                ..BESIDE
            },
            "invalid_group_name",
        ),
    ] {
        assert_eq!(spawner.spawn("grouped", ask), Err(refusal.to_owned()));
    }
    assert!(spawner.ledger().spawns.is_empty());
    for method in [
        "split_beside",
        "create_worktree",
        "create_tab",
        "start_agent",
    ] {
        assert_eq!(spawner.count(method), 0, "{method}");
    }
}

/// A spawn that names a group puts the tab it opens in the operator's group
/// of that name in the child's checkout, made when missing, and leaves the
/// group in front as it was (with-hide/hide#4265).
#[test]
fn a_group_spawn_puts_its_own_tab_in_the_named_group() {
    let spawner = local_spawner();
    let front = |spawner: &Spawner| {
        let runtime = spawner.runtime.lock().unwrap();
        let node = runtime.node.as_str().to_owned();
        runtime
            .workspace_views
            .as_ref()
            .unwrap()
            .views
            .get(&node, "/srv/fresh")
            .map(|view| view.agent_groups.selected.clone())
    };
    let before = front(&spawner);
    spawner
        .spawn(
            "grouped",
            Ask {
                beside: false,
                branch: "fresh",
                group: Some("commander"),
                ..BESIDE
            },
        )
        .unwrap();
    let runtime = spawner.runtime.lock().unwrap();
    let node = runtime.node.as_str().to_owned();
    let store = runtime.workspace_views.as_ref().unwrap();
    let view = store
        .views
        .get(&node, "/srv/fresh")
        .expect("the child's checkout");
    let group = view
        .agent_groups
        .items
        .iter()
        .find(|group| group.name == "commander" && group.role.is_none())
        .expect("the named group, made");
    // The tab is in the group, or waits for the engine's listing to go there.
    let placed = group.layout.tree.displays().count() == 1
        || store.agent_placements.values().any(|(key, placed, _, _)| {
            key == &(node.clone(), "/srv/fresh".to_owned())
                && placed.as_deref() == Some(group.id.as_str())
        });
    assert!(placed, "the spawn's tab goes in the group");
    drop(runtime);
    assert_eq!(front(&spawner).flatten(), before.flatten());
}

/// The caller's tab as its device lays it out, the caller alone in it, on
/// screen with a window attached that has drawn none of it yet.
fn caller_shown(spawner: &Spawner) {
    let mut guard = spawner.runtime.lock().unwrap();
    // The caller's tab and checkout in the device's pass (`spawner`), which
    // keeps its workspaces: the caller is found in them.
    let tab = format!("remote:{DEVICE}:tab:w2:t1");
    let checkout = format!("remote:{DEVICE}:checkout:w2");
    let session = guard.snapshot.status.remote[0]
        .session
        .as_mut()
        .expect("the device's pass");
    session.pane_layouts = vec![crate::model::RemotePaneLayoutSnapshot {
        workspace_id: format!("remote:{DEVICE}:workspace:w2"),
        tab_id: tab.clone(),
        focused_pane_id: spawner.actor.pane_id.clone(),
        zoomed: false,
        frames: vec![crate::model::RemotePaneLayoutFrame {
            pane_id: spawner.actor.pane_id.clone(),
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        }],
    }];
    guard.snapshot.navigator.focused_workspace_id = None;
    guard.snapshot.navigator.focused_checkout_id = Some(checkout.clone());
    guard.visible_tab_ids.insert(checkout, tab.clone());
    guard.ui_attached = true;
    assert_eq!(guard.shown_agent_tabs(), [tab]);
}

/// The same tab drawn by the window, which measured it `canvas` px wide with
/// cells of 8 px 8 px in from each side, or drew it where it measures nothing.
/// The report is filed under the caller's pane as the core names it, as the
/// window names it.
fn caller_drawn(spawner: &Spawner, canvas: Option<f64>) {
    caller_shown(spawner);
    let mut guard = spawner.runtime.lock().unwrap();
    // The window reports the caller's grid as it reports every pane's: the
    // same `terminal_resize`, its measure filed under the core's own name for
    // the device's pane, the frame's.
    let (font_size, font_family) = (
        guard.snapshot.ui_state.terminal_font_size,
        guard.snapshot.ui_state.terminal_font_family.clone(),
    );
    let floor = canvas.map(|canvas| {
        json!({
            "cell_px": 8.0, "canvas_px": canvas, "inset_px": 8.0, "base_cell_px": 8.0,
            "scale": 1.0, "font_size": font_size, "font_family": font_family,
        })
    });
    let resize = serde_json::to_vec(&json!({
        "schema_version": SCHEMA_VERSION, "kind": "terminal_resize",
        "payload": {"pane_id": spawner.actor.pane_id, "rows": 24, "cols": 30, "floor": floor},
    }))
    .unwrap();
    guard.dispatch_json(&resize);
}

/// A split that would leave the caller or the child under the pane floor is
/// refused before anything is reserved or created, with the next step of
/// opening the agent in a new tab, and so is one the caller's window draws
/// but has not measured; the least pane that splits holds two floors and two
/// insets.
#[test]
fn a_beside_spawn_from_a_pane_too_narrow_to_split_creates_nothing() {
    let spawner = spawner();
    let nothing_made = |spawner: &Spawner| {
        assert!(spawner.ledger().spawns.is_empty());
        for method in ["split_beside", "create_tab", "start_agent"] {
            assert_eq!(spawner.count(method), 0, "{method}");
        }
    };
    caller_drawn(&spawner, None);
    assert_eq!(
        spawner.spawn("unmeasured", BESIDE),
        Err("beside_unmeasured".to_owned())
    );
    nothing_made(&spawner);
    caller_drawn(&spawner, Some(319.0));
    assert_eq!(
        spawner.spawn("narrow", BESIDE),
        Err("beside_too_narrow".to_owned())
    );
    nothing_made(&spawner);
    caller_drawn(&spawner, Some(320.0));
    assert_eq!(spawner.spawn("wide", BESIDE).unwrap()["pane"], "w2:p1");
}

/// An agent in a tab the window has not drawn (a project opened from the
/// command line while the window shows Home, a tab not shown since the app
/// started) splits beside itself with a window attached: nothing of the tab
/// is drawn under the floor.
#[test]
fn a_beside_spawn_from_a_tab_the_window_has_not_drawn_splits() {
    let spawner = spawner();
    caller_shown(&spawner);
    assert_eq!(spawner.spawn("undrawn", BESIDE).unwrap()["pane"], "w2:p1");
}

/// A core no window draws, a server's, judges no floor: nothing is drawn
/// under it there, and `--beside` splits as it always did.
#[test]
fn a_beside_spawn_on_a_core_no_window_draws_splits() {
    let spawner = spawner();
    spawner.runtime.lock().unwrap().ui_attached = false;
    assert_eq!(
        spawner.spawn("windowless", BESIDE).unwrap()["pane"],
        "w2:p1"
    );
}

/// B10: a split the engine refuses fails the spawn with its reason and opens no
/// tab in its place.
#[test]
fn a_refused_split_fails_the_spawn_without_a_tab() {
    let spawner = spawner();
    spawner.device.lock().unwrap().split_refused = true;
    assert_eq!(
        spawner.spawn("refused", BESIDE),
        Err("beside_pane_unavailable".to_owned())
    );
    assert_eq!(spawner.count("create_tab"), 0);
    assert_eq!(spawner.count("start_agent"), 0);
    assert_eq!(spawner.device.lock().unwrap().panes.len(), 1);
}

/// B12: the same intent asked again with only `--beside` changed is another
/// request, refused rather than answered with the first one's agent.
#[test]
fn an_intent_reused_with_another_placement_is_refused() {
    let spawner = spawner();
    spawner.spawn("placed", BESIDE).unwrap();
    assert_eq!(
        spawner.spawn(
            "placed",
            Ask {
                beside: false,
                ..BESIDE
            }
        ),
        Err("intent_conflict".to_owned())
    );
}

pub(super) const LOCAL_CHECKOUT: &str = "/checkouts/fixture";

/// A registered caller agent in pane `sender` of this machine, working in the
/// fixture's checkout, with this machine's engine laid out as one tab.
pub(super) fn local_spawner() -> Spawner {
    let turn = crate::coordination::SPAWN_TURN
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let (runtime, mut actor, _, path) = crate::runtime::delivery::tests::fixture(root.path());
    actor.session = crate::engine::tokens::session_digest("native-parent");
    let folders = Arc::default();
    let device = Arc::new(Mutex::new(Device {
        caller: "sender".into(),
        checkout: LOCAL_CHECKOUT.into(),
        panes: vec![("sender".into(), None)],
        ..Default::default()
    }));
    let fake = device_engine(device.clone());
    {
        let mut guard = runtime.lock().unwrap();
        let payload: crate::sidebar::SessionSnapshotPayload =
            serde_json::from_value(json!({"agents": [{
                "id": "sender", "pane_id": "sender", "agent": "codex", "agent_status": "working",
                "state_change_seq": 1, "lineage_session": actor.session,
            }]}))
            .unwrap();
        guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
        guard.ingest_kit_report(
            crate::node::TEST_NODE,
            &hide_kit::KitReport {
                codex_daemon: Some(true),
                ..Default::default()
            },
        );
        guard.live = Some(live::LiveContext {
            socket_path: fake.scope(),
            runtime: std::sync::Weak::new(),
            notifier: ChangeNotifier::noop(),
            engine: fake.engine(),
            node: Arc::new(Node {
                folders: Arc::clone(&folders),
            }),
        });
        guard.own_node = Arc::new(Node {
            folders: Arc::clone(&folders),
        });
        guard.snapshot.pane_layouts = vec![crate::model::PaneLayoutSnapshot {
            workspace_id: "workspace".into(),
            tab_id: "t1".into(),
            focused_pane_id: "sender".into(),
            zoomed: false,
            root: crate::model::PaneLayoutNodeSnapshot::Pane {
                pane_id: "sender".into(),
            },
        }];
    }
    let mut state = ledger::Ledger::default();
    crate::coordination::apply(
        &mut state,
        &actor,
        &crate::coordination::Mutation::Register {
            record: AgentRecord {
                id: String::new(),
                name: Some("sender".into()),
                machine: crate::node::TEST_NODE.into(),
                host_scope: "fixture".into(),
                native_machine: "machine-local".into(),
                session: "native-parent".into(),
                instance: "sender".into(),
                pane: "sender".into(),
                parent: None,
                origin: None,
                project: None,
                actor: actor.clone(),
                ended: false,
                ended_explicitly: false,
                terminal_id: None,
                forked: false,
                successor: None,
                end: None,
                said_at: None,
                child_turn: None,
            },
            check: false,
        },
        1,
    )
    .unwrap();
    store::save(&path, &state).unwrap();
    runtime
        .lock()
        .unwrap()
        .publish_delivery(Arc::new(store::load(&path).unwrap()), false);
    let (worker, client) = Worker::spawn(
        Arc::downgrade(&runtime),
        ChangeNotifier::noop(),
        path.clone(),
    )
    .unwrap();
    Spawner {
        checkout: LOCAL_CHECKOUT,
        _turn: turn,
        _root: root,
        runtime,
        actor,
        device,
        fake,
        path,
        _worker: worker,
        client,
        folders,
    }
}

/// B1, B2, B4 on this machine: a handoff beside the caller is split right of
/// it, drawn at once until the engine's layout lists it, and is an operator-owned
/// root with no watch.
#[test]
fn a_local_beside_handoff_is_drawn_at_once_beside_its_caller() {
    let spawner = local_spawner();
    let mut ask = BESIDE;
    ask.parent = None;
    let child = spawner.spawn("handoff", ask).unwrap();
    assert_eq!(child["pane"], "w2:p1");
    assert_eq!(child["parent"], Value::Null);
    assert_eq!(child["watch"], Value::Null);
    assert_eq!(spawner.count("split_beside"), 1);
    assert_eq!(spawner.count("create_tab"), 0);
    let runtime = spawner.runtime.lock().unwrap();
    assert!(
        runtime
            .pane_operations
            .values()
            .any(|operation| operation.created_pane_id.as_deref() == Some("w2:p1")),
        "the split is drawn before the engine's layout lists it"
    );
}

/// A start that makes its worktree on this machine asks for the catalog
/// again: with no window the Git watch rests, so nothing else would list the
/// new worktree and a mission made in it would not find its project
/// (`Runtime::worktree_made_here`). One that opens a worktree already there
/// changed nothing in Git and asks for nothing.
#[test]
fn a_start_that_makes_its_worktree_here_asks_for_the_catalog() {
    let reads_asked = |unmade: bool| {
        let spawner = local_spawner();
        spawner.device.lock().unwrap().unmade = unmade;
        let asked = || {
            let runtime = spawner.runtime.lock().unwrap();
            runtime.worktrees_request().generation
        };
        let before = asked();
        let child = spawner
            .spawn(
                "own-tab",
                Ask {
                    parent: None,
                    beside: false,
                    branch: "fresh",
                    ..BESIDE
                },
            )
            .unwrap();
        assert_eq!(child["project"], "/srv/fresh");
        assert_eq!(spawner.count("create_worktree"), usize::from(unmade));
        asked() - before
    };
    assert_eq!(reads_asked(false), 0);
    assert_eq!(reads_asked(true), 1);
}

/// The split's label is cleared once the record names the pane, and running
/// the same command after the spawn completed answers the same agent without
/// asking the engine about the checkout again, even when it no longer could.
#[test]
fn a_completed_beside_spawn_asked_again_stays_offline() {
    let spawner = spawner();
    let child = spawner.spawn("done", BESIDE).unwrap();
    assert_eq!(
        spawner.device.lock().unwrap().panes[1],
        ("w2:p1".to_owned(), None),
        "the label leaves the pane once the record names it"
    );
    spawner.device.lock().unwrap().worktree_gone = true;
    let lists = spawner.count("worktree_path");
    assert_eq!(spawner.spawn("done", BESIDE).unwrap()["id"], child["id"]);
    assert_eq!(spawner.count("worktree_path"), lists);
}

/// A split the engine will not label cannot be found by a retry, so it is closed
/// and the spawn fails with nothing left beside the caller.
#[test]
fn a_split_that_cannot_be_labelled_is_closed() {
    let spawner = spawner();
    spawner.device.lock().unwrap().rename_refused = true;
    assert_eq!(
        spawner.spawn("unlabelled", BESIDE),
        Err("beside_pane_unavailable".to_owned())
    );
    assert_eq!(spawner.count("close_pane"), 1);
    assert_eq!(spawner.device.lock().unwrap().panes.len(), 1);
    assert_eq!(spawner.count("start_agent"), 0);
}

impl Spawner {
    /// A child asked for as the CLI asks with neither `--repo` nor
    /// `--branch`, or with `repo` alone, admitted by the core under its lock
    /// and run off it as hided runs it.
    fn spawn_in_folder(
        &self,
        intent: &str,
        beside: bool,
        machine: Option<&str>,
        repo: Option<&str>,
    ) -> Result<Value, String> {
        self.folder_command(intent, beside, machine, repo, !beside, None)
    }

    fn folder_command(
        &self,
        intent: &str,
        beside: bool,
        machine: Option<&str>,
        repo: Option<&str>,
        parent: bool,
        task: Option<crate::coordination::SpawnTask>,
    ) -> Result<Value, String> {
        let prepared = {
            let mut runtime = self.runtime.lock().unwrap();
            runtime.install_delivery_client(self.client.clone());
            let context = runtime
                .workspace_control_query(
                    &self.actor.device_id,
                    &self.actor.pane_id,
                    crate::workspace_control::Query::Info,
                )
                .expect("the caller's checkout")
                .context;
            runtime.prepare_delivery(
                &self.actor.device_id,
                &self.actor.pane_id,
                &context,
                None,
                crate::delivery::Command::Agents {
                    command: Command::Spawn {
                        pick: None,
                        mission: None,
                        plan_node: None,
                        plan: None,
                        parent: parent.then(|| "here".to_owned()),
                        machine: machine.map(str::to_owned),
                        name: "worker".into(),
                        intent: intent.into(),
                        kind: "codex".into(),
                        repo: repo.map(str::to_owned),
                        branch: None,
                        path: None,
                        args: Vec::new(),
                        launch: Default::default(),
                        task,
                        brief: None,
                        beside,
                        group: None,
                        profile: None,
                    },
                },
            )?
        };
        prepared.run(Duration::from_secs(30))
    }

    /// The caller's folder, read as a plain folder, whose workspace the
    /// engine lists under the folder's owner mark.
    fn own_folder(&self) {
        self.runtime.lock().unwrap().catalog_paths =
            path_read(self.checkout, Some(hide_project::ProjectKind::Folder));
        let mark = crate::checkout_owner::owner_mark(crate::node::TEST_NODE, self.checkout);
        self.device.lock().unwrap().owners = vec![("w2".into(), Some(mark))];
    }

    /// The start of automation `a-1`'s run in the caller's folder, as the
    /// automation asks it: Hide's own automation role, on a worker.
    fn spawn_for_automation(&self, intent: &str) -> Result<Value, String> {
        let (client, authority, actor) = {
            let mut runtime = self.runtime.lock().unwrap();
            runtime.install_delivery_client(self.client.clone());
            runtime.hide_delivery(crate::runtime::automations::AUTOMATION_ROLE)?
        };
        crate::coordination::run(
            client,
            authority,
            actor,
            Command::Spawn {
                pick: None,
                mission: None,
                plan_node: None,
                plan: None,
                parent: None,
                machine: None,
                name: "worker".into(),
                intent: intent.into(),
                kind: "codex".into(),
                repo: Some(self.checkout.to_owned()),
                branch: None,
                path: None,
                args: Vec::new(),
                launch: Default::default(),
                task: Some(crate::coordination::SpawnTask {
                    kind: crate::coordination::TaskKind::Automation,
                    target: Some("a-1".into()),
                }),
                brief: Some("the run's prompt".into()),
                beside: false,
                group: None,
                profile: None,
            },
        )
    }
}

/// with-hide/hide#2479: an agent in a connected device's plain-folder
/// project asks for a child with neither `--repo` nor `--branch`, and once
/// the device's helper has read the folder the child starts in that folder
/// on that device, in a new tab of the folder's owner, with no worktree
/// asked for or made; the record says it works in the folder, and the same
/// command again answers the same agent.
#[test]
fn a_spawn_without_repo_or_branch_starts_the_child_in_the_callers_folder() {
    let spawner = spawner();
    let mark = crate::checkout_owner::owner_mark(DEVICE, CHECKOUT);
    spawner.device.lock().unwrap().owners = vec![("w2".into(), Some(mark))];
    // Before the device's helper read the folder, it may still be Git.
    assert_eq!(
        spawner.spawn_in_folder("folder", false, None, None),
        Err("spawn_project_loading".to_owned())
    );
    // A folder the helper could not read stays so until it changes.
    device_read(&spawner, Fact::Refused("No such file or directory".into()));
    assert_eq!(
        spawner.spawn_in_folder("folder", false, None, None),
        Err("spawn_folder_unreadable".to_owned())
    );
    device_read(
        &spawner,
        Fact::Known(project(hide_project::ProjectKind::Folder)),
    );
    let child = spawner
        .spawn_in_folder("folder", false, None, None)
        .unwrap();
    assert_eq!(child["pane"], "w2:p1");
    assert_eq!(child["project"], CHECKOUT);
    assert_eq!(
        spawner.device.lock().unwrap().launched,
        [("w2".to_owned(), CHECKOUT.to_owned())],
        "one tab, in the folder's owner, in the folder"
    );
    for method in ["worktree_path", "create_worktree", "create_workspace"] {
        assert_eq!(spawner.count(method), 0, "{method}");
    }
    let record = &spawner.ledger().spawns[0];
    assert!(record.folder);
    assert_eq!(record.branch(), None);
    assert_eq!(
        (record.repo.as_str(), record.path.as_deref()),
        (CHECKOUT, Some(CHECKOUT))
    );
    assert_eq!(
        spawner
            .spawn_in_folder("folder", false, None, None)
            .unwrap()["id"],
        child["id"]
    );
    assert_eq!(spawner.device.lock().unwrap().launched.len(), 1);
    // Naming the folder with `--repo` alone is the same spawn.
    assert_eq!(
        spawner
            .spawn_in_folder("folder", false, None, Some(CHECKOUT))
            .unwrap()["id"],
        child["id"]
    );
    // Once the folder became a Git repository, the spawn it admitted is
    // still its own, while a new one there needs a branch.
    device_read(
        &spawner,
        Fact::Known(project(hide_project::ProjectKind::Git)),
    );
    assert_eq!(
        spawner
            .spawn_in_folder("folder", false, None, None)
            .unwrap()["id"],
        child["id"]
    );
    assert_eq!(
        spawner.spawn_in_folder("another", false, None, None),
        Err(is_git(CHECKOUT))
    );
    assert_eq!(spawner.device.lock().unwrap().launched.len(), 1);
}

/// `CHECKOUT` as a device's helper reads it: a Project of `kind`.
fn project(kind: hide_project::ProjectKind) -> hide_project::ProjectFacts {
    hide_project::ProjectFacts {
        root: CHECKOUT.into(),
        checkout_root: CHECKOUT.into(),
        kind,
        branch: None,
        linked_worktree: false,
    }
}

/// The device's helper answers `fact` for `CHECKOUT`, and its catalog
/// follows.
fn device_read(spawner: &Spawner, fact: Fact) {
    let mut runtime = spawner.runtime.lock().unwrap();
    let facts = runtime.device_facts.entry(DEVICE.into()).or_default();
    facts.facts.insert(CHECKOUT.into(), fact);
    runtime.refresh_device_catalog(DEVICE);
}

/// A caller on this machine, beside the connected device of `spawner()`:
/// the same fixture with this machine's `sender` registered and speaking.
pub(super) fn caller_here_with_device() -> Spawner {
    let mut spawner = spawner();
    let actor = Actor {
        pane_id: "sender".into(),
        name: "sender".into(),
        kind: "codex".into(),
        device_id: crate::node::TEST_NODE.into(),
        session: crate::engine::tokens::session_digest("native-parent"),
    };
    let payload: crate::sidebar::SessionSnapshotPayload =
        serde_json::from_value(json!({"agents": [{
            "id": "sender", "pane_id": "sender", "agent": "codex", "agent_status": "working",
            "state_change_seq": 1, "lineage_session": actor.session,
        }]}))
        .unwrap();
    let mut state = spawner.ledger();
    crate::coordination::apply(
        &mut state,
        &actor,
        &crate::coordination::Mutation::Register {
            record: AgentRecord {
                id: String::new(),
                name: Some("sender".into()),
                machine: crate::node::TEST_NODE.into(),
                host_scope: "fixture".into(),
                native_machine: "machine-local".into(),
                session: "native-parent".into(),
                instance: "sender".into(),
                pane: "sender".into(),
                parent: None,
                origin: None,
                project: None,
                actor: actor.clone(),
                ended: false,
                ended_explicitly: false,
                terminal_id: None,
                forked: false,
                successor: None,
                end: None,
                said_at: None,
                child_turn: None,
            },
            check: false,
        },
        2,
    )
    .unwrap();
    store::save(&spawner.path, &state).unwrap();
    {
        let mut runtime = spawner.runtime.lock().unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
        runtime.publish_delivery(Arc::new(store::load(&spawner.path).unwrap()), false);
    }
    spawner.actor = actor;
    spawner.checkout = LOCAL_CHECKOUT;
    spawner
}

/// A caller on this machine starts a child in a connected device's
/// plain-folder project with `--machine` and `--repo` alone (review of
/// #2494): a machine it cannot start on is refused as such before any
/// folder is judged, and once the device's helper read the folder as one,
/// the child starts in it there, in the folder's owner, with no worktree.
#[test]
fn a_caller_here_starts_a_child_in_a_devices_plain_folder() {
    let spawner = caller_here_with_device();
    let mark = crate::checkout_owner::owner_mark(DEVICE, CHECKOUT);
    spawner.device.lock().unwrap().owners = vec![("w2".into(), Some(mark))];
    let unknown = spawner
        .spawn_in_folder("there", false, Some("nowhere"), Some(CHECKOUT))
        .unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&unknown).0,
        "machine_unknown"
    );
    assert_eq!(
        spawner.spawn_in_folder("there", false, Some(DEVICE), Some(CHECKOUT)),
        Err("spawn_project_loading".to_owned())
    );
    device_read(
        &spawner,
        Fact::Known(project(hide_project::ProjectKind::Folder)),
    );
    let child = spawner
        .spawn_in_folder("there", false, Some(DEVICE), Some(CHECKOUT))
        .unwrap();
    assert_eq!(child["pane"], "remote:mini:pane:w2:p1");
    assert_eq!(
        spawner.device.lock().unwrap().launched,
        [("w2".to_owned(), CHECKOUT.to_owned())]
    );
    for method in ["worktree_path", "create_worktree", "create_workspace"] {
        assert_eq!(spawner.count(method), 0, "{method}");
    }
    let record = spawner
        .ledger()
        .spawns
        .into_iter()
        .find(|record| record.intent.ends_with("there"))
        .expect("the spawn's record");
    assert!(record.folder);
    assert_eq!(record.repo, CHECKOUT);
}

fn is_git(folder: &str) -> String {
    crate::coordination::refusal("spawn_repo_required", &format!("{folder} is a Git project"))
}

impl Spawner {
    /// A start in `folder` of `machine` handed straight to the executor, as
    /// a queued one is.
    fn run_in_folder(&self, intent: &str, machine: &str, folder: &str) -> Result<Value, String> {
        let context = self
            .runtime
            .lock()
            .unwrap()
            .workspace_control_query(
                &self.actor.device_id,
                &self.actor.pane_id,
                crate::workspace_control::Query::Info,
            )
            .expect("the caller's checkout")
            .context;
        crate::coordination::run(
            self.client.clone(),
            crate::delivery::worker::Authority {
                caller: self.actor.pane_id.clone(),
                context,
                also_reads: Vec::new(),
                proven: crate::delivery::worker::Proven::Now,
                registers: Vec::new(),
                written: None,
            },
            self.actor.clone(),
            Command::Spawn {
                pick: None,
                mission: None,
                plan_node: None,
                plan: None,
                parent: Some("here".to_owned()),
                machine: Some(machine.to_owned()),
                name: "worker".into(),
                intent: intent.into(),
                kind: "codex".into(),
                repo: Some(folder.to_owned()),
                branch: None,
                path: None,
                args: Vec::new(),
                launch: Default::default(),
                task: None,
                brief: None,
                beside: false,
                group: None,
                profile: None,
            },
        )
    }
}

/// A device's projects arrive with its first session: until then a folder
/// there is still loading, never refused as unheld; once they are listed, a
/// folder no project holds may open on the device.
#[test]
fn a_folder_of_a_device_whose_projects_have_not_arrived_is_loading() {
    const FOLDER: &str = "/srv/notes";
    let spawner = caller_here_with_device();
    let ask = || spawner.spawn_in_folder("early", false, Some(DEVICE), Some(FOLDER));
    for remote in &mut spawner.runtime.lock().unwrap().snapshot.status.remote {
        remote.session = None;
    }
    assert_eq!(ask(), Err("spawn_project_loading".to_owned()));
    device_read(
        &spawner,
        Fact::Known(project(hide_project::ProjectKind::Folder)),
    );
    owner(&spawner, DEVICE, FOLDER);
    ask().unwrap();
    assert_temporary(&spawner.runtime, DEVICE, FOLDER);
}

fn owner(spawner: &Spawner, device: &str, path: &str) {
    let mark = crate::checkout_owner::owner_mark(device, path);
    spawner.device.lock().unwrap().owners = vec![("w2".into(), Some(mark))];
}

fn assert_temporary(runtime: &Arc<Mutex<Runtime>>, device: &str, path: &str) {
    let runtime = runtime.lock().unwrap();
    let mut registrations = runtime
        .snapshot
        .ui_state
        .workspace_registrations
        .iter()
        .filter(|row| row.device_id == device && row.path == path);
    let row = registrations.next().expect("the started agent's project");
    assert!(
        row.temporary
            .as_ref()
            .is_some_and(|temp| temp.opener.is_none())
    );
    assert!(registrations.next().is_none());
}

#[test]
fn an_unheld_folder_opens_once_where_the_agent_starts() {
    for device in [None, Some(DEVICE)] {
        let spawner = if device.is_some() {
            caller_here_with_device()
        } else {
            local_spawner()
        };
        let machine = device.unwrap_or(crate::node::TEST_NODE);
        let (asked, path) = if device.is_some() {
            (r"C:\Users\me\notes", "C:/Users/me/notes")
        } else {
            ("/home/me/notes", "/home/me/notes")
        };
        owner(&spawner, machine, path);
        let start = || spawner.spawn_in_folder("notes", false, device, Some(asked));
        let child = start().unwrap();
        assert_eq!(start().unwrap()["id"], child["id"]);
        assert_eq!(
            spawner.device.lock().unwrap().launched,
            [("w2".to_owned(), path.to_owned())]
        );
        assert_eq!(spawner.ledger().spawns.len(), 1);
        assert_temporary(&spawner.runtime, machine, path);
    }
}

#[test]
fn an_independent_start_on_an_older_host_distinguishes_unlisted_from_git() {
    let root = tempfile::tempdir().unwrap();
    let (host, ..) = crate::runtime::delivery::tests::fixture(root.path());
    let spawner = caller_here_with_device();
    pair_device(&spawner, &host, true);
    let start =
        |path| spawner.folder_command("older", false, Some(DEVICE), Some(path), false, None);
    assert_eq!(start("/home/me/notes"), Err("update_needed".into()));
    assert_eq!(start(LOCAL_CHECKOUT), Err(is_git(LOCAL_CHECKOUT)));
    assert!(spawner.ledger().spawns.is_empty());
}

#[test]
fn an_unlisted_folder_waits_for_a_late_child_and_replays_offline() {
    use crate::coordination::identity_wait::{self, Step};
    let spawner = local_spawner();
    let node = crate::node::TEST_NODE;
    let path = "/home/me/late";
    owner(&spawner, node, path);
    spawner.device.lock().unwrap().late_session = true;
    let start = || spawner.spawn_in_folder("late", false, None, Some(path));
    assert_eq!(
        crate::coordination::split_refusal(&start().unwrap_err()).0,
        "native_identity_unavailable"
    );
    assert!(
        !spawner
            .runtime
            .lock()
            .unwrap()
            .snapshot
            .ui_state
            .workspace_registrations
            .iter()
            .any(|row| row.path == path)
    );
    // The shell is already visible while the identity is still unknown.
    // Neither closing it nor asking again may treat it as a kept project.
    {
        let mut core = spawner.runtime.lock().unwrap();
        let mut row = core.snapshot.navigator.workspaces[0].clone();
        row.id = "w2".into();
        row.path = path.into();
        row.registered = false;
        row.checkouts[0].path = path.into();
        let panes = &mut row.checkouts[0].tabs[0].panes;
        panes.truncate(1);
        panes[0].id = "w2:p1".into();
        panes[0].terminal_id = Some("terminal-w2:p1".into());
        core.snapshot.navigator.workspaces.push(row);
        core.retain_project_before_last_pane_closes("w2:p1");
        assert!(core.row_registrations.is_empty());
        assert!(
            !core
                .snapshot
                .ui_state
                .workspace_registrations
                .iter()
                .any(|r| r.path == path)
        );
    }
    assert!(
        crate::runtime::spawn_folder::prepare(
            &spawner.runtime,
            node,
            path,
            crate::coordination::FolderStart::Open,
            Duration::from_secs(1)
        )
        .unwrap()
        .is_some()
    );
    let wait = spawner.ledger().identity_waits[0].id.clone();
    let agent = fake::session(json!({"agents":[child_row()]}))
        .agents
        .remove(0);
    let settled = identity_wait::settle(
        &Arc::downgrade(&spawner.runtime),
        node,
        &wait,
        Step::Bind(Box::new(agent)),
    )
    .unwrap();
    assert_temporary(&spawner.runtime, node, path);
    assert_eq!(start().unwrap()["id"], settled["bound"]);
    assert_eq!(spawner.count("start_agent"), 1);
}

#[test]
fn a_device_caller_cannot_probe_another_machines_folder() {
    let spawner = spawner();
    assert_eq!(
        spawner.spawn_in_folder(
            "probe",
            false,
            Some(crate::node::TEST_NODE),
            Some("/somewhere/else")
        ),
        Err("machine_not_permitted".into())
    );
    assert!(spawner.ledger().spawns.is_empty());
}

#[test]
fn unlisted_folder_starts_share_the_open_limit_even_when_a_read_fails() {
    let spawner = local_spawner();
    let open = || {
        crate::runtime::spawn_folder::prepare(
            &spawner.runtime,
            crate::node::TEST_NODE,
            "/home/me/notes",
            crate::coordination::FolderStart::Open,
            Duration::from_secs(1),
        )
    };
    let held = crate::coordination::executor::hold_start_line("busy");
    for _ in 0..7 {
        assert_eq!(
            spawner.spawn_in_folder("later", false, None, Some("/home/me/notes")),
            Err("spawn_busy".into())
        );
    }
    drop(held);
    let reading = spawner
        .runtime
        .lock()
        .unwrap()
        .project_opens
        .spawn
        .claim(std::time::Instant::now())
        .unwrap();
    assert_eq!(open().err().as_deref(), Some("project_open_busy"));
    drop(reading);
    // A completed judgment no longer occupies the slot while starting.
    let _first = open().unwrap().unwrap();
    for _ in 2..6 {
        assert_eq!(
            spawner.spawn_in_folder("missing", false, None, Some("/somewhere/else")),
            Err("spawn_folder_missing".into())
        );
    }
    assert_eq!(open().err().as_deref(), Some("project_open_rate_limited"));
    assert!(spawner.ledger().spawns.is_empty());
}

#[test]
fn an_automation_still_needs_its_project_before_the_folder_is_read() {
    let spawner = local_spawner();
    let task = crate::coordination::SpawnTask {
        kind: crate::coordination::TaskKind::Automation,
        target: Some("a-1".into()),
    };
    let path = "/somewhere/else";
    assert_eq!(
        spawner.folder_command("automation", false, None, Some(path), false, Some(task)),
        Err(CheckoutKind::unheld(path))
    );
    // The project can also disappear after the automation was queued.
    spawner
        .runtime
        .lock()
        .unwrap()
        .snapshot
        .navigator
        .workspaces
        .clear();
    assert_eq!(
        spawner.spawn_for_automation("queued"),
        Err(CheckoutKind::unheld(LOCAL_CHECKOUT))
    );
    assert!(spawner.ledger().spawns.is_empty());
}

#[test]
fn a_refused_folder_or_failed_start_adds_no_project() {
    let spawner = local_spawner();
    let before = spawner
        .runtime
        .lock()
        .unwrap()
        .snapshot
        .ui_state
        .workspace_registrations
        .clone();
    let start = |path: &str| spawner.spawn_in_folder("notes", false, None, Some(path));
    assert_eq!(start("/somewhere/else"), Err("spawn_folder_missing".into()));
    assert_eq!(start("/home/me"), Err("spawn_home_confirmation".into()));
    assert_eq!(
        start("/home/me/link"),
        Err(crate::coordination::refusal(
            "spawn_folder_unreadable",
            "outside_root"
        ))
    );
    assert_eq!(start("/home/me/repo/src"), Err(is_git("/home/me/repo/src")));
    assert!(spawner.ledger().spawns.is_empty());
    owner(&spawner, crate::node::TEST_NODE, "/home/me/notes");
    spawner.device.lock().unwrap().lost_reads = 1;
    assert!(start("/home/me/notes").is_err());
    assert_eq!(
        spawner
            .runtime
            .lock()
            .unwrap()
            .snapshot
            .ui_state
            .workspace_registrations,
        before
    );
}

/// How the paired machine of these tests and the caller's know each other.
const HOST_KEY: &str = "b2";
const CALLER_KEY: &str = "a1";

/// The paired machine's own core as the caller's daemon reaches it; while
/// `silent` holds a code, the call ends with it and no answer.
struct HostCore(Arc<Mutex<Runtime>>, Arc<Mutex<Option<&'static str>>>);

impl crate::core_calls::CoreLink for HostCore {
    fn project(&self, _: &str, command: Value, _: Duration) -> Result<Value, String> {
        if let Some(code) = *self.1.lock().unwrap() {
            if code == "legacy" {
                return Ok(json!({"kind": null}));
            }
            return Err(code.to_owned());
        }
        Runtime::core_project(&self.0, &CALLER_KEY.repeat(32), &command)?.run()
    }
    fn call(
        &self,
        _: &str,
        _: &crate::core_calls::Party,
        asked: &crate::core_calls::Asked,
        _: Duration,
    ) -> Result<Value, String> {
        let crate::core_calls::Asked::Delivery(command) = asked else {
            panic!("expected a forwarded start")
        };
        let crate::delivery::Command::Agents {
            command: Command::Spawn {
                repo: Some(path), ..
            },
        } = command.as_ref()
        else {
            panic!("expected a folder")
        };
        if path == LOCAL_CHECKOUT {
            return Err(is_git(path));
        }
        Err(crate::coordination::refusal(
            "spawn_repo_required",
            &format!("no project of that machine holds {path}"),
        ))
    }
    fn settings(&self, _: &str, _: Duration) -> Result<Value, String> {
        unreachable!("a start with a parent asks only about its folder")
    }
    fn store(&self, _: &str, _: Duration) -> Result<Vec<u8>, String> {
        unreachable!("a start with a parent asks only about its folder")
    }
    fn usage(&self, _: &str, _: Value, _: Duration) -> Result<Value, String> {
        unreachable!("a start with a parent asks only about its folder")
    }
    fn catalog(&self, _: &str, _: Duration) -> Result<Value, String> {
        unreachable!("a start with a parent asks only about its folder")
    }
    fn bot_call(&self, _: &str, _: Value, _: Duration) -> Result<Value, String> {
        Err("machine_unavailable".into())
    }

    fn outbox_moved(&self) {}
}

/// The daemon tells `runtime` of one paired machine.
fn hears_peer(runtime: &Arc<Mutex<Runtime>>, machine: Value) {
    let event = serde_json::to_vec(&json!({
        "schema_version": SCHEMA_VERSION,
        "kind": "peer_machines",
        "payload": { "machines": [machine] },
    }))
    .unwrap();
    runtime.lock().unwrap().dispatch_json(&event);
}

/// Makes the connected device of `spawner` a paired machine that runs a Hide
/// of its own, `host`, which the caller's machine opens; its hello named
/// `project_kind` when `answers`. Returns what makes its core fall silent.
fn pair_device(
    spawner: &Spawner,
    host: &Arc<Mutex<Runtime>>,
    answers: bool,
) -> Arc<Mutex<Option<&'static str>>> {
    let peer = |key: &str, device: &str, opens: Value, opened_by: Value| {
        json!({
            "key": key.repeat(32), "device_id": device, "name": device,
            "opens": opens, "opened_by": opened_by, "connected": true,
            "path": "direct", "project_kind": answers,
            "reason": null, "update": null,
        })
    };
    hears_peer(
        host,
        peer(CALLER_KEY, "laptop", Value::Null, json!("active")),
    );
    hears_peer(
        &spawner.runtime,
        peer(HOST_KEY, DEVICE, json!("active"), Value::Null),
    );
    let mut runtime = spawner.runtime.lock().unwrap();
    runtime
        .snapshot
        .ui_state
        .device_registrations
        .iter_mut()
        .find(|registration| registration.id == DEVICE)
        .expect("the device")
        .origin = crate::model::LinkOrigin::Peer {
        key: HOST_KEY.repeat(32),
        switched: true,
    };
    let silent = Arc::new(Mutex::new(None));
    runtime.set_core_link(Arc::new(HostCore(Arc::clone(host), Arc::clone(&silent))));
    silent
}

/// with-hide/hide#3755: a paired machine's projects are listed by its own
/// Hide, which the caller's core never hears. A child asked for in a
/// plain-folder project of that machine is judged by its answer: it starts
/// in the folder there, and a folder it still reads, a Git project, a folder
/// that is missing and a build that cannot answer are refused with
/// nothing reserved.
#[test]
fn a_caller_here_starts_a_child_in_a_paired_machines_own_plain_folder() {
    // The paired machine's own Hide, with `LOCAL_CHECKOUT` its project.
    let root = tempfile::tempdir().unwrap();
    let (host, ..) = crate::runtime::delivery::tests::fixture(root.path());
    host.lock().unwrap().snapshot.git_worktrees_loading = false;
    host.lock().unwrap().own_node = Arc::new(Node::default());
    let spawner = caller_here_with_device();
    let mark = crate::checkout_owner::owner_mark(DEVICE, LOCAL_CHECKOUT);
    spawner.device.lock().unwrap().owners = vec![("w2".into(), Some(mark))];
    let ask = |intent: &str, folder: &str| {
        spawner.spawn_in_folder(intent, false, Some(DEVICE), Some(folder))
    };

    pair_device(&spawner, &host, false);
    assert_eq!(
        ask("there", LOCAL_CHECKOUT),
        Err("update_needed".to_owned())
    );
    let silent = pair_device(&spawner, &host, true);
    // A core that does not answer in time, or takes no more calls, leaves
    // the machine unavailable.
    for code in ["delivery_timeout", "capacity"] {
        *silent.lock().unwrap() = Some(code);
        assert_eq!(
            ask("there", LOCAL_CHECKOUT),
            Err("machine_unavailable".to_owned()),
            "{code}"
        );
    }
    *silent.lock().unwrap() = Some("legacy");
    assert_eq!(ask("there", "/home/me/notes"), Err("update_needed".into()));
    *silent.lock().unwrap() = None;
    assert_eq!(
        ask("there", LOCAL_CHECKOUT),
        Err("spawn_project_loading".to_owned())
    );
    // While that machine still lists its projects, none of its folders is
    // told unheld.
    host.lock().unwrap().snapshot.git_worktrees_loading = true;
    assert_eq!(
        ask("there", "/somewhere/else"),
        Err("spawn_project_loading".to_owned())
    );
    host.lock().unwrap().snapshot.git_worktrees_loading = false;
    // It answers only a machine allowed to open it.
    assert_eq!(
        Runtime::core_project(&host, &"c3".repeat(32), &json!({ "path": LOCAL_CHECKOUT })).err(),
        Some(crate::access::MACHINE_NOT_PERMITTED.to_owned())
    );
    host.lock().unwrap().catalog_paths =
        path_read(LOCAL_CHECKOUT, Some(hide_project::ProjectKind::Git));
    host.lock().unwrap().snapshot.navigator.workspaces[0].is_git = true;
    assert_eq!(ask("there", LOCAL_CHECKOUT), Err(is_git(LOCAL_CHECKOUT)));
    assert_eq!(
        ask("there", r"C:\ci-runner"),
        Err(crate::coordination::refusal("spawn_outside_home", "paired"))
    );
    assert_eq!(
        ask("there", "/somewhere/else"),
        Err("spawn_folder_missing".to_owned())
    );
    // A start run without the core's preparation, as one that waited in a
    // queue is, is judged by the paired machine all the same.
    assert_eq!(
        spawner.run_in_folder("queued", DEVICE, "/somewhere/else"),
        Err("spawn_folder_missing".to_owned())
    );
    assert!(spawner.ledger().spawns.is_empty());
    assert_eq!(spawner.count("launch_tab"), 0);

    host.lock().unwrap().catalog_paths =
        path_read(LOCAL_CHECKOUT, Some(hide_project::ProjectKind::Folder));
    host.lock().unwrap().snapshot.navigator.workspaces[0].is_git = false;
    let child = ask("there", LOCAL_CHECKOUT).unwrap();
    assert_eq!(child["pane"], "remote:mini:pane:w2:p1");
    assert_eq!(
        spawner.device.lock().unwrap().launched,
        [("w2".to_owned(), LOCAL_CHECKOUT.to_owned())]
    );
    for method in ["worktree_path", "create_worktree", "create_workspace"] {
        assert_eq!(spawner.count(method), 0, "{method}");
    }
    let record = &spawner.ledger().spawns[0];
    assert!(record.folder);
    assert_eq!(record.repo, LOCAL_CHECKOUT);
}

#[test]
fn a_paired_start_can_report_its_pane_before_the_node_reports_its_folder() {
    const PATH: &str = "C:/Users/me/notes";
    let root = tempfile::tempdir().unwrap();
    let (host, ..) = crate::runtime::delivery::tests::fixture(root.path());
    host.lock().unwrap().snapshot.git_worktrees_loading = false;
    host.lock().unwrap().own_node = Arc::new(Node::default());
    let spawner = caller_here_with_device();
    pair_device(&spawner, &host, true);
    let key = CALLER_KEY.repeat(32);
    let tell = |folder: Option<&str>| {
        let event = json!({
            "schema_version": SCHEMA_VERSION,
            "kind": "guest_panes",
            "payload": {"resumed": true, "guests": [{
                "device_id": "laptop", "key": key,
                "panes": [{"id":"guest:laptop:pane:w2:p1","pane":"w2:p1",
                           "since_unix_ms":1,"folder":folder}]
            }]}
        });
        host.lock()
            .unwrap()
            .dispatch_json(&serde_json::to_vec(&event).unwrap());
    };
    tell(None);
    let report = json!({"path": PATH, "open": true, "started": "w2:p1"});
    assert_eq!(
        Runtime::core_project(&host, &key, &report)
            .unwrap()
            .run_within(std::time::Duration::ZERO),
        Err("spawn_project_loading".into())
    );
    assert!(
        !host
            .lock()
            .unwrap()
            .snapshot
            .ui_state
            .workspace_registrations
            .iter()
            .any(|row| row.path == PATH)
    );
    let pending = Runtime::core_project(&host, &key, &report).unwrap();
    std::thread::scope(|scope| {
        let reply = scope.spawn(move || pending.run());
        tell(Some(PATH));
        assert_eq!(reply.join().unwrap().unwrap()["root"], PATH);
    });
    assert_temporary(&host, crate::node::TEST_NODE, PATH);
}

#[test]
fn a_paired_folder_is_kept_only_by_the_host_and_only_after_a_start() {
    const PATH: &str = "C:/Users/me/notes";
    let root = tempfile::tempdir().unwrap();
    let (host, ..) = crate::runtime::delivery::tests::fixture(root.path());
    host.lock().unwrap().snapshot.git_worktrees_loading = false;
    host.lock().unwrap().own_node = Arc::new(Node::default());
    let spawner = caller_here_with_device();
    let silent = pair_device(&spawner, &host, true);
    // Guest requests cannot occupy the host's own opening window.
    let _held = host
        .lock()
        .unwrap()
        .project_opens
        .spawn
        .claim(std::time::Instant::now())
        .unwrap();
    owner(&spawner, DEVICE, PATH);
    let start =
        || spawner.spawn_in_folder("there", false, Some(DEVICE), Some(r"C:\Users\me\notes"));
    let registered = |runtime: &Arc<Mutex<Runtime>>| {
        runtime
            .lock()
            .unwrap()
            .snapshot
            .ui_state
            .workspace_registrations
            .iter()
            .any(|row| row.path == PATH)
    };
    // The folder was admitted, then the device stopped answering before
    // the pane could be used. Dropping the attempt needs no cleanup call.
    spawner.device.lock().unwrap().lost_reads = 1;
    assert!(start().is_err());
    assert!(!registered(&host));
    *silent.lock().unwrap() = Some("machine_unavailable");
    assert_eq!(start(), Err("machine_unavailable".into()));
    assert!(!registered(&host));
    *silent.lock().unwrap() = None;
    let report = json!({"path":PATH, "open":true, "started":"w2:p1"});
    assert_eq!(
        Runtime::core_project(&host, &CALLER_KEY.repeat(32), &report)
            .and_then(|reply| reply.run_within(std::time::Duration::ZERO)),
        Err("spawn_project_loading".into())
    );
    host.lock().unwrap().snapshot.navigator.guest_panes = serde_json::from_value(json!([{
        "device_id": "laptop", "key": CALLER_KEY.repeat(32),
        "panes":[{"id":"guest:laptop:pane:w2:p1","pane":"w2:p1","since_unix_ms":1,"folder":PATH}]
    }]))
    .unwrap();
    // A pane with exactly the right name and folder on another guest
    // cannot be used as proof. Even a valid report loses its authority
    // when the grant is withdrawn during the check on the node.
    let key = CALLER_KEY.repeat(32);
    host.lock().unwrap().snapshot.navigator.guest_panes[0].key = HOST_KEY.repeat(32);
    assert_eq!(
        Runtime::core_project(&host, &key, &report)
            .and_then(|reply| reply.run_within(std::time::Duration::ZERO)),
        Err("spawn_project_loading".into())
    );
    host.lock().unwrap().snapshot.navigator.guest_panes[0].key = key.clone();
    let pending = Runtime::core_project(&host, &key, &report).unwrap();
    let grant = host.lock().unwrap().snapshot.navigator.peers[0]
        .opened_by
        .take();
    assert_eq!(pending.run(), Err("machine_not_permitted".into()));
    assert!(!registered(&host));
    host.lock().unwrap().snapshot.navigator.peers[0].opened_by = grant;
    // A late session binds the real child while its host is unreachable.
    // The original intent still owes the host the folder, never another start.
    use crate::coordination::identity_wait::{self, Step};
    spawner.device.lock().unwrap().late_session = true;
    assert_eq!(
        crate::coordination::split_refusal(&start().unwrap_err()).0,
        "native_identity_unavailable"
    );
    let wait = spawner.ledger().identity_waits[0].id.clone();
    let agent = fake::session(json!({"agents":[child_row()]}))
        .agents
        .remove(0);
    *silent.lock().unwrap() = Some("machine_unavailable");
    assert_eq!(
        identity_wait::settle(
            &Arc::downgrade(&spawner.runtime),
            DEVICE,
            &wait,
            Step::Bind(Box::new(agent))
        ),
        Err("machine_unavailable".into())
    );
    let bound = spawner.ledger().spawns[0].clone();
    assert!(!bound.completed);
    assert!(!registered(&host));
    *silent.lock().unwrap() = Some("spawn_project_loading");
    spawner.device.lock().unwrap().late_session = false;
    let refused = start().unwrap_err();
    assert_eq!(
        crate::coordination::split_refusal(&refused),
        ("spawn_project_loading", Some("started"))
    );
    assert!(!registered(&host));
    *silent.lock().unwrap() = None;
    let child = start().unwrap();
    assert_eq!(child["id"], bound.child.unwrap());
    assert_eq!(child["id"], start().unwrap()["id"]);
    assert_eq!(spawner.count("start_agent"), 1);
    assert_temporary(&host, crate::node::TEST_NODE, PATH);
    assert!(!registered(&spawner.runtime));
    assert_eq!(spawner.device.lock().unwrap().launched.len(), 1);
}

#[test]
fn adding_an_outside_folder_allows_the_same_windows_start() {
    let spawner = caller_here_with_device();
    let start = || spawner.spawn_in_folder("runner", false, Some(DEVICE), Some(r"C:\ci-runner"));
    assert_eq!(
        start(),
        Err(crate::coordination::refusal("spawn_outside_home", "ssh"))
    );
    assert!(spawner.ledger().spawns.is_empty());
    let path = "C:/ci-runner";
    {
        let mut core = spawner.runtime.lock().unwrap();
        core.ingest_device_registration(
            DEVICE,
            path,
            String::new(),
            None,
            Ok(hide_node_link::register::Registrable {
                root: path.into(),
                is_git: false,
            }),
        );
        core.device_facts
            .entry(DEVICE.into())
            .or_default()
            .facts
            .insert(
                path.into(),
                Fact::Known(project(hide_project::ProjectKind::Folder)),
            );
        core.refresh_device_catalog(DEVICE);
    }
    owner(&spawner, DEVICE, path);
    assert_eq!(start().unwrap()["project"], path);
    assert_eq!(spawner.device.lock().unwrap().launched.len(), 1);
}

/// A plain folder's agent opened beside its caller splits the caller's
/// pane in the folder, as in a worktree, without asking about worktrees.
#[test]
fn a_folder_spawn_beside_its_caller_splits_in_the_folder() {
    let spawner = local_spawner();
    spawner.runtime.lock().unwrap().catalog_paths =
        path_read(LOCAL_CHECKOUT, Some(hide_project::ProjectKind::Folder));
    let child = spawner.spawn_in_folder("beside", true, None, None).unwrap();
    assert_eq!(child["pane"], "w2:p1");
    assert_eq!(spawner.count("split_beside"), 1);
    assert_eq!(spawner.count("worktree_path"), 0);
    assert!(spawner.ledger().spawns[0].folder);
}

/// An automation's run works unattended, so its folder is read as its
/// machine has it now: the catalog read the folder as a plain folder, the
/// folder is gone since, and the run's spawn is refused as gone with no pane
/// made, where a pane would open in the home folder instead. The folder back,
/// the same intent starts in it.
#[test]
fn an_automation_spawn_into_a_folder_gone_since_it_was_read_makes_no_pane() {
    let spawner = local_spawner();
    spawner.own_folder();
    *spawner.folders.lock().unwrap() = [false].into();
    assert_eq!(
        spawner.spawn_for_automation("run"),
        Err(crate::coordination::FOLDER_GONE.to_owned())
    );
    for method in [
        "launch_tab",
        "create_tab",
        "create_workspace",
        "start_agent",
    ] {
        assert_eq!(spawner.count(method), 0, "{method}");
    }
    assert!(
        spawner.ledger().spawns.is_empty(),
        "a refused start reserves nothing"
    );
    *spawner.folders.lock().unwrap() = [true].into();
    // A stale read of the same listed project must not override the node.
    spawner.runtime.lock().unwrap().catalog_paths = path_read(LOCAL_CHECKOUT, None);
    let child = spawner.spawn_for_automation("run").unwrap();
    assert_eq!(child["pane"], "w2:p1");
    assert_eq!(spawner.count("start_agent"), 1);
}

/// A folder there when the run's pane was made and gone when its start
/// would be typed: the shell that pane runs may sit in the home folder, so
/// nothing is typed, the unused pane closes, and the spawn is refused as
/// gone. An ordinary spawn is not asked about its folder.
#[test]
fn an_automation_start_is_not_typed_once_its_folder_is_gone() {
    let spawner = local_spawner();
    spawner.own_folder();
    *spawner.folders.lock().unwrap() = [true, false].into();
    assert_eq!(
        spawner.spawn_for_automation("run"),
        Err(crate::coordination::FOLDER_GONE.to_owned())
    );
    assert_eq!(spawner.count("launch_tab"), 1);
    assert_eq!(spawner.count("start_agent"), 0);
    assert_eq!(spawner.count("close_pane"), 1);
    // The folder gone for good, a spawn for no automation starts as before.
    let child = spawner
        .spawn_in_folder("ordinary", false, None, None)
        .unwrap();
    assert_eq!(child["pane"], "w2:p1");
    assert_eq!(spawner.count("start_agent"), 1);
}

/// with-hide/hide#2479: in a Git project `--repo` and `--branch` stay
/// required, and a folder its machine has not read yet, one it could not
/// read (a `.git` link to a missing repository, or gone), or a missing
/// folder is refused before anything is reserved or made. A row that is
/// not Git is a plain folder only on the node's own answer.
#[test]
fn a_git_project_keeps_repo_and_branch_required() {
    let spawner = local_spawner();
    fn row(runtime: &mut Runtime) -> &mut crate::model::WorkspaceSnapshot {
        &mut runtime.snapshot.navigator.workspaces[0]
    }
    row(&mut spawner.runtime.lock().unwrap()).is_git = true;
    assert_eq!(
        spawner.spawn_in_folder("git", false, None, None),
        Err(is_git(LOCAL_CHECKOUT))
    );
    assert_eq!(
        spawner.spawn_in_folder("git", false, None, Some(LOCAL_CHECKOUT)),
        Err(is_git(LOCAL_CHECKOUT))
    );
    row(&mut spawner.runtime.lock().unwrap()).is_git = false;
    assert_eq!(
        spawner.spawn_in_folder("unread", false, None, None),
        Err("spawn_project_loading".to_owned())
    );
    spawner.runtime.lock().unwrap().catalog_paths = path_read(LOCAL_CHECKOUT, None);
    assert_eq!(
        spawner.spawn_in_folder("unreadable", false, None, None),
        Err("spawn_folder_unreadable".to_owned())
    );
    let mut gone = hide_node_link::catalog::PathFacts::default();
    gone.paths.insert(
        LOCAL_CHECKOUT.into(),
        hide_node_link::catalog::PathFact {
            comparison: LOCAL_CHECKOUT.into(),
            exists: false,
            project: None,
            project_unread: None,
            repository: None,
        },
    );
    spawner.runtime.lock().unwrap().catalog_paths =
        Arc::new(crate::workspace::PathIndex::new(gone));
    assert_eq!(
        spawner.spawn_in_folder("gone", false, None, None),
        Err("spawn_folder_unreadable".to_owned())
    );
    spawner.runtime.lock().unwrap().catalog_paths =
        path_read(LOCAL_CHECKOUT, Some(hide_project::ProjectKind::Folder));
    assert_eq!(
        spawner.spawn_in_folder("unknown", false, None, Some("/somewhere/else")),
        Err("spawn_folder_missing".into())
    );
    assert!(spawner.ledger().spawns.is_empty());
    for method in [
        "worktree_path",
        "create_worktree",
        "launch_tab",
        "start_agent",
    ] {
        assert_eq!(spawner.count(method), 0, "{method}");
    }
}

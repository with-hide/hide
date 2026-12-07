//! `hide agent end` (with-hide/hide-private#676): ending a registration
//! closes the pane its agent ran in, unless `--keep-pane`, and keeps the
//! conversation under 보관됨 for 이어가기.
//!
//! The caller is registered on this machine and its worker runs on the
//! connected device `mini`, whose engine is a fake that closes the panes it
//! is asked to; this machine has no engine at all, so a close that went
//! anywhere but the worker's machine would fail instead of passing unseen.
//! [`ending_here`] puts caller and worker on this machine instead, whose
//! engine is then the fake and the device has none.

use super::device_catalog::{engine_workspace, session};
use super::*;
use crate::coordination::{AgentRecord, Command};
use crate::delivery::{Actor, ledger, store, worker::Worker};
use crate::handle::ChangeNotifier;
use crate::runtime::delivery::tests::{authority, fixture};
use crate::session_archive::{ArchivePhase, ArchiveRecord, Resume};
use serde_json::{Value, json};

const DEVICE: &str = "mini";
const PATH: &str = "/srv/repo";
/// The worker's pane as the device's engine names it, and as this core does.
const DEVICE_PANE: &str = "t1";
const PANE: &str = "remote:mini:pane:t1";
const TERMINAL: &str = "terminal-t1";
const SESSION: &str = "native-worker";
/// A linked worktree of the device's project `PATH`.
const WORKTREE: &str = "/srv/repo-worker";
/// The caller's and the worker's panes when both run on this machine, in
/// the tree fixture's listed checkout.
const HERE_CALLER: &str = "w1:p1";
const HERE_PANE: &str = "w1:p2";

/// The device's panes, each with the terminal it runs, and whether the
/// engine refuses the next close.
#[derive(Default)]
struct Panes {
    open: Vec<(String, String)>,
    close_refused: bool,
}

fn pane_engine(panes: Arc<Mutex<Panes>>) -> Fake {
    FakeEngine::start(move |method, params| {
        let mut panes = panes.lock().unwrap();
        match method {
            "pane_terminal" => match panes.open.iter().find(|(pane, _)| *pane == params["pane"]) {
                Some((_, terminal)) => reply(terminal.clone()),
                None => refused("pane_not_found", "the pane does not exist"),
            },
            "close_pane" if panes.close_refused => refused("internal_error", "the close timed out"),
            "close_pane" => {
                panes.open.retain(|(pane, _)| *pane != params["pane"]);
                reply(())
            }
            // The delivery store's own passes over the device.
            "session" => reply(fake::session(json!({}))),
            "report_pane_tokens" => reply(()),
            other => panic!("unexpected {other}"),
        }
    })
}

struct Ending {
    /// The worker's pane as this core names it, and as its engine does.
    pane: &'static str,
    engine_pane: &'static str,
    /// Where the caller's pane is, as the delivery store checks it.
    context: crate::workspace_control::Context,
    _turn: std::sync::MutexGuard<'static, ()>,
    _root: tempfile::TempDir,
    runtime: Arc<Mutex<Runtime>>,
    actor: Actor,
    panes: Arc<Mutex<Panes>>,
    fake: Fake,
    path: PathBuf,
    _worker: Worker,
    client: crate::delivery::worker::Client,
}

/// A caller registered as `agent-1` on this machine and its worker
/// `agent-2`, a Codex agent in pane `t1` of the device, running `SESSION`.
fn ending() -> Ending {
    let turn = crate::coordination::SPAWN_TURN
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let (runtime, mut actor, _, path) = fixture(root.path());
    // The ledger keeps the digest of the native session, which is what the
    // caller's pane must show for it to be that participant.
    actor.session = crate::engine::tokens::session_digest("native-parent");
    let caller: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
        {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working",
            "state_change_seq":1,"lineage_session":actor.session},
    ]}))
    .unwrap();
    runtime
        .lock()
        .unwrap()
        .observe_delivery_laid(crate::node::TEST_NODE, &caller, None, None);
    let panes = Arc::new(Mutex::new(Panes {
        open: vec![(DEVICE_PANE.to_owned(), TERMINAL.to_owned())],
        close_refused: false,
    }));
    let fake = pane_engine(panes.clone());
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
        guard.install_remote_control(RemoteControlContext::new(
            DEVICE,
            fake.engine(),
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
        ));
        show(&mut guard, Some(SESSION));
    }
    let worker = Actor {
        pane_id: PANE.into(),
        name: "worker".into(),
        kind: "codex".into(),
        device_id: DEVICE.into(),
        session: crate::engine::tokens::session_digest(SESSION),
    };
    registered(
        (PANE, DEVICE_PANE),
        turn,
        root,
        runtime,
        actor,
        ("sender", worker, DEVICE_PANE, SESSION),
        (panes, fake),
        path,
    )
}

/// The same caller and worker, both on this machine: the caller in
/// `HERE_CALLER`, the worker in `HERE_PANE` of the listed checkout, and
/// this machine's engine the fake. Its rows carry no reference-proven
/// session facts, as an agent the label reader has not confirmed yet.
fn ending_here() -> Ending {
    let turn = crate::coordination::SPAWN_TURN
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let (runtime, mut actor, _, path) = fixture(root.path());
    actor.pane_id = HERE_CALLER.into();
    actor.session = crate::engine::tokens::session_digest("native-parent");
    let panes = Arc::new(Mutex::new(Panes {
        open: vec![(HERE_PANE.to_owned(), TERMINAL.to_owned())],
        close_refused: false,
    }));
    let fake = pane_engine(panes.clone());
    {
        let mut guard = runtime.lock().unwrap();
        guard.restore_hint_pending = false;
        guard.live = Some(fake.live());
        show_here(&mut guard, Some(SESSION));
        assert!(
            guard
                .snapshot
                .navigator
                .agents
                .iter()
                .any(|row| row.pane_id == HERE_PANE && row.row_facts.is_none()),
            "the worker's row, its session file not confirmed"
        );
    }
    let worker = Actor {
        pane_id: HERE_PANE.into(),
        name: "worker".into(),
        kind: "codex".into(),
        device_id: crate::node::TEST_NODE.into(),
        session: crate::engine::tokens::session_digest(SESSION),
    };
    registered(
        (HERE_PANE, HERE_PANE),
        turn,
        root,
        runtime,
        actor,
        (HERE_CALLER, worker, HERE_PANE, SESSION),
        (panes, fake),
        path,
    )
}

/// This machine's session as the core holds it: the caller in
/// `HERE_CALLER` and, with a conversation, the worker running it in
/// `HERE_PANE`.
fn show_here(runtime: &mut Runtime, conversation: Option<&str>) {
    use super::tree_close::{tree_catalog, tree_payload};
    let present: &[&str] = match conversation {
        Some(_) => &[HERE_CALLER, HERE_PANE],
        None => &[HERE_CALLER],
    };
    let mut payload = tree_payload(present, &[]);
    for agent in &mut payload.agents {
        if agent.pane_id.as_deref() == Some(HERE_CALLER) {
            agent.agent = Some("codex".into());
            agent.agent_session = Some(crate::sidebar::SessionAgentSessionPayload {
                kind: "id".into(),
                value: "native-parent".into(),
            });
            agent.lineage_session = crate::engine::tokens::session_digest("native-parent");
        } else {
            agent.agent = Some("codex".into());
            agent.agent_session =
                conversation.map(|conversation| crate::sidebar::SessionAgentSessionPayload {
                    kind: "id".into(),
                    value: conversation.into(),
                });
            agent.lineage_session = conversation.and_then(crate::engine::tokens::session_digest);
        }
    }
    runtime.ingest_session_with_catalog(Ok(payload.clone()), Some(tree_catalog()));
    runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
}

/// Registers `actor` as `agent-1` and `worker` as `agent-2` in
/// `worker_pane` with `TERMINAL` and `worker_session`, and starts the
/// delivery store.
#[allow(clippy::too_many_arguments)] // the fixture's parts, each kept
fn registered(
    (pane, engine_pane): (&'static str, &'static str),
    turn: std::sync::MutexGuard<'static, ()>,
    root: tempfile::TempDir,
    runtime: Arc<Mutex<Runtime>>,
    actor: Actor,
    (caller_pane, worker, worker_pane, worker_session): (&str, Actor, &str, &str),
    (panes, fake): (Arc<Mutex<Panes>>, Fake),
    path: PathBuf,
) -> Ending {
    let mut state = ledger::Ledger::default();
    for (record, machine, session, pane, terminal, parent) in [
        (
            &actor,
            crate::node::TEST_NODE,
            "native-parent",
            caller_pane,
            None,
            None,
        ),
        (
            &worker,
            worker.device_id.as_str(),
            worker_session,
            worker_pane,
            Some(TERMINAL),
            Some("agent-1"),
        ),
    ] {
        crate::coordination::apply(
            &mut state,
            &actor,
            &crate::coordination::Mutation::Register {
                record: AgentRecord {
                    id: String::new(),
                    name: Some(record.name.clone()),
                    machine: machine.into(),
                    host_scope: machine.into(),
                    native_machine: format!("machine-{machine}"),
                    session: session.into(),
                    instance: pane.into(),
                    pane: pane.into(),
                    terminal_id: terminal.map(str::to_owned),
                    parent: parent.map(str::to_owned),
                    origin: None,
                    project: None,
                    actor: record.clone(),
                    ended: false,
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
    }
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
    let mut context = authority(&actor).context;
    if caller_pane == HERE_CALLER {
        context = runtime
            .lock()
            .unwrap()
            .workspace_control_query(
                crate::node::TEST_NODE,
                HERE_CALLER,
                crate::workspace_control::Query::Info,
            )
            .unwrap()
            .context;
    }
    ready_archive_protections(&mut runtime.lock().unwrap());
    Ending {
        pane,
        engine_pane,
        context,
        _turn: turn,
        _root: root,
        runtime,
        actor,
        panes,
        fake,
        path,
        _worker: worker,
        client,
    }
}

/// The device's session as the core holds it: pane `t1` in the project's
/// checkout with an agent running `conversation` in it, or, with none, no
/// pane at all.
fn show(runtime: &mut Runtime, conversation: Option<&str>) {
    show_at(runtime, PATH, conversation);
}

/// [`show`] with the pane in `path`.
fn show_at(runtime: &mut Runtime, path: &str, conversation: Option<&str>) {
    let tabs: &[(&str, &str)] = match conversation {
        Some(_) => &[(DEVICE_PANE, path)],
        None => &[],
    };
    let mut reported = session(vec![engine_workspace(DEVICE, "w1", path, tabs)]);
    if let Some(conversation) = conversation {
        reported.agents = project_agents(
            crate::sidebar::owned_label_fixture(json!({"agents": [{
                "id": PANE, "pane_id": PANE, "agent": "codex", "agent_status": "idle",
                "state_change_seq": 1, "cwd": path,
                "agent_session": {"kind": "id", "value": conversation},
                "lineage_session": crate::engine::tokens::session_digest(conversation),
            }]}))
            .unwrap(),
        )
        .agents;
    }
    runtime.ingest_remote_session(DEVICE, Ok(reported));
}

impl Ending {
    fn end(&self, keep_pane: bool) -> Result<Value, String> {
        crate::coordination::run(
            self.client.clone(),
            crate::delivery::worker::Authority {
                context: self.context.clone(),
                ..authority(&self.actor)
            },
            self.actor.clone(),
            Command::End {
                id: "agent-2".into(),
                actor: None,
                keep_pane,
            },
        )
    }

    fn worker_ended(&self) -> bool {
        store::load(&self.path).unwrap().agents[1].ended
    }

    fn open(&self) -> Vec<String> {
        let panes = self.panes.lock().unwrap();
        panes.open.iter().map(|(pane, _)| pane.clone()).collect()
    }

    fn closes(&self) -> usize {
        self.fake
            .methods()
            .iter()
            .filter(|method| **method == "close_pane")
            .count()
    }

    fn archive(&self) -> Vec<ArchiveRecord> {
        let runtime = self.runtime.lock().unwrap();
        let archive = &runtime.snapshot.ui_state.session_archive;
        archive.records.values().cloned().collect()
    }
}

/// #676: the worker's pane closes, which ends its holder, its shell and the
/// agent under them, and its conversation waits under 보관됨, where
/// 이어가기 resumes it; ending it again closes nothing more.
#[test]
fn ending_an_agent_closes_its_pane_and_keeps_its_conversation_for_resume() {
    let ending = ending();
    let answer = ending.end(false).unwrap();
    assert_eq!(answer["id"], "agent-2");
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["conversation"], "archived");
    assert!(ending.worker_ended());
    assert!(ending.open().is_empty(), "the worker's pane closed");

    let [record] = ending.archive().try_into().expect("one archived session");
    assert_eq!(record.phase, ArchivePhase::Archived);
    let member = record.root();
    assert_eq!(
        (
            member.machine.as_str(),
            member.kind.as_str(),
            member.native_session_id.as_str(),
            member.checkout_path.as_str(),
        ),
        (DEVICE, "codex", SESSION, PATH)
    );
    assert_eq!(member.registration, None, "the registration ended");
    {
        let mut runtime = ending.runtime.lock().unwrap();
        let member = |runtime: &Runtime| {
            let archive = &runtime.snapshot.ui_state.session_archive;
            let record = archive.records.values().next().expect("still archived");
            record.root().clone()
        };
        // Until the device's next session read the closed pane is still
        // listed with the conversation; that is no resume of it.
        assert!(!member(&runtime).closed);
        runtime.advance_session_archive();
        assert_eq!(member(&runtime).resume, Resume::Idle);
        show(&mut runtime, None);
        runtime.advance_session_archive();
        assert!(member(&runtime).closed, "its pane left the listing");
        let rows = &runtime.snapshot.navigator.archived_sessions;
        assert!(rows.len() == 1 && rows[0].listed, "under 보관됨: {rows:?}");
        // A pane that shows the conversation from then on resumed it, even
        // one the engine gave the same id, and the record leaves 보관됨.
        let (_, records) = crate::diagnostics::capture(|| show(&mut runtime, Some(SESSION)));
        assert!(
            records
                .iter()
                .any(|record| record["kind"] == "session_archive.resumed"
                    && record["pane_id"] == PANE),
            "{records:?}"
        );
        runtime.advance_session_archive();
        assert!(runtime.snapshot.ui_state.session_archive.records.is_empty());
        show(&mut runtime, None);
    }

    let again = ending.end(false).unwrap();
    assert_eq!(again["pane"], "gone");
    assert_eq!(again["conversation"], "none");
    assert_eq!(ending.closes(), 1);
    assert!(ending.archive().is_empty());
}

/// `--keep-pane` ends only the registration, as every end did before.
#[test]
fn keeping_the_pane_ends_only_the_registration() {
    let ending = ending();
    let answer = ending.end(true).unwrap();
    assert_eq!(answer["pane"], "kept");
    assert_eq!(answer["conversation"], "none");
    assert!(ending.worker_ended());
    assert_eq!(ending.open(), [DEVICE_PANE]);
    assert_eq!(ending.closes(), 0);
    assert!(ending.archive().is_empty());
}

/// A pane that shows another conversation now is no longer the
/// registration's to close.
#[test]
fn a_pane_running_another_conversation_is_left_open() {
    let ending = ending();
    show(&mut ending.runtime.lock().unwrap(), Some("another"));
    let answer = ending.end(false).unwrap();
    assert_eq!(answer["pane"], "other_agent");
    assert!(ending.worker_ended());
    assert_eq!(ending.open(), [DEVICE_PANE]);
    assert_eq!(ending.closes(), 0);
    assert!(ending.archive().is_empty());
}

/// A pane id that now names another terminal is not the agent's pane.
#[test]
fn a_pane_id_now_running_another_terminal_is_left_open() {
    let ending = ending();
    ending.panes.lock().unwrap().open[0].1 = "terminal-later".into();
    let answer = ending.end(false).unwrap();
    assert_eq!(answer["pane"], "gone");
    assert_eq!(ending.closes(), 0);
    assert_eq!(ending.open(), [DEVICE_PANE]);
}

/// A close the engine does not take leaves the registration ended, as an end
/// always did, and says so; the same command closes the pane once the engine
/// takes it.
#[test]
fn a_refused_close_is_answered_and_the_same_command_closes_the_pane() {
    let ending = ending();
    ending.panes.lock().unwrap().close_refused = true;
    let (refusal, records) = crate::diagnostics::capture(|| ending.end(false));
    assert_eq!(refusal, Err("pane_close_failed".to_owned()));
    assert!(
        records
            .iter()
            .any(|record| record["kind"] == "agent.end_pane_failed"
                && record["agent_id"] == "agent-2"),
        "{records:?}"
    );
    assert!(ending.worker_ended());
    assert_eq!(ending.open(), [DEVICE_PANE]);
    assert!(ending.archive().is_empty(), "nothing closed, nothing kept");

    ending.panes.lock().unwrap().close_refused = false;
    let answer = ending.end(false).unwrap();
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["conversation"], "archived");
    assert!(ending.open().is_empty());
}

/// A full archive makes room for the ended conversation from its oldest
/// archived session: the conversation is kept, and the oldest record goes
/// with its sessions' lines in Hide's record, through the delete the archive
/// already has (operator decision 2026-11-11, replacing B12's refusal).
#[test]
fn a_full_archive_keeps_the_ended_conversation_and_drops_its_oldest_session() {
    use crate::session_archive::{
        ArchiveId, MAX_ARCHIVED_SESSIONS, fixture_member, fixture_record,
    };
    let ending = ending();
    let client = crate::links::worker::LinkClient::full_mailbox_for_test();
    let (oldest, newer) = (ArchiveId::new().unwrap(), ArchiveId::new().unwrap());
    {
        let mut runtime = ending.runtime.lock().unwrap();
        runtime.links_work.client = Some(client.clone());
        let archive = &mut runtime.snapshot.ui_state.session_archive;
        let members = (1..MAX_ARCHIVED_SESSIONS - 1)
            .map(|n| fixture_member(&format!("newer-{n}"), (n > 1).then_some("newer-1")))
            .collect();
        archive
            .admit(
                newer.clone(),
                fixture_record(members, 2),
                &|_| false,
                &|_| false,
            )
            .unwrap();
        archive
            .admit(
                oldest.clone(),
                fixture_record(
                    vec![
                        fixture_member("oldest", None),
                        fixture_member("oldest-child", Some("oldest")),
                    ],
                    1,
                ),
                &|_| false,
                &|_| false,
            )
            .unwrap();
        assert_eq!(archive.count(), MAX_ARCHIVED_SESSIONS);
    }
    let (answer, records) = crate::diagnostics::capture(|| ending.end(false));
    let answer = answer.unwrap();
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["conversation"], "archived");
    assert!(ending.open().is_empty());
    assert!(
        records
            .iter()
            .any(|record| record["kind"] == "session_archive.evicted"
                && record["archive_id"] == oldest.as_str()),
        "{records:?}"
    );
    let deletes = client.deletes_for_test();
    assert_eq!(deletes.len(), 1);
    assert_eq!(deletes[0].0, oldest.as_str());
    assert_eq!(
        deletes[0]
            .1
            .iter()
            .map(|session| session.session_id.as_str())
            .collect::<Vec<_>>(),
        ["oldest", "oldest-child"]
    );

    // The delete runs against the real on-disk store, as the link worker
    // does. Reopening it proves both members' Hide records went and an
    // unrelated session stayed; native conversation files are never owned
    // by this delete (session-archive D-15).
    let store_path = ending._root.path().join("archive-links.sqlite3");
    let mut identities = deletes[0].1.clone();
    let mut kept = identities[0].clone();
    kept.session_id = "kept".into();
    identities.push(kept.clone());
    let (mut store, _) = crate::links::store::LinkStore::open(&store_path).unwrap();
    store
        .apply_panes(
            &identities
                .iter()
                .map(|session| crate::links::PaneFact {
                    device_id: session.device_id.clone(),
                    agent: session.agent.clone(),
                    session_id: session.session_id.clone(),
                    cwd: "/repo".into(),
                    branch: None,
                })
                .collect::<Vec<_>>(),
            1,
        )
        .unwrap();
    assert_eq!(store.held(&identities).unwrap().len(), 3);
    store.delete_sessions(&deletes[0].1).unwrap();
    drop(store);
    let (store, _) = crate::links::store::LinkStore::open(&store_path).unwrap();
    assert_eq!(
        store.held(&identities).unwrap(),
        [kept].into_iter().collect()
    );

    // The link worker's answer, then the writer's receipt, remove it.
    let mut runtime = ending.runtime.lock().unwrap();
    assert!(runtime.ingest_archive_record_deleted(oldest.as_str().to_owned(), Ok(())));
    let archive = &runtime.snapshot.ui_state.session_archive;
    assert!(!archive.records.contains_key(&oldest));
    assert!(archive.records.contains_key(&newer));
    assert!(
        archive
            .find(DEVICE, "codex", SESSION)
            .is_some_and(|(id, _)| *id != newer),
        "the ended conversation is archived"
    );
    assert_eq!(archive.count(), MAX_ARCHIVED_SESSIONS - 1);
    assert!(
        runtime
            .snapshot
            .navigator
            .archived_sessions
            .iter()
            .all(|row| row.id != oldest.as_str())
    );
}

/// A failed eviction enqueue leaves the prior archive intact and does not
/// turn a worker failure into archive_full or let repeated ends grow it.
#[test]
fn an_unavailable_or_full_delete_worker_does_not_admit_past_the_archive_cap() {
    use crate::session_archive::{
        ArchiveId, MAX_ARCHIVED_SESSIONS, fixture_member, fixture_record,
    };
    for full in [false, true] {
        let ending = ending();
        let client = crate::links::worker::LinkClient::open_mailbox_for_test();
        if full {
            for n in 0..64 {
                client
                    .delete_sessions(format!("other-{n}"), vec![])
                    .unwrap();
            }
        }
        let id = ArchiveId::new().unwrap();
        {
            let mut runtime = ending.runtime.lock().unwrap();
            runtime.links_work.client = full.then(|| client.clone());
            runtime.snapshot.ui_state.session_archive.records.insert(
                id.clone(),
                fixture_record(
                    (0..MAX_ARCHIVED_SESSIONS)
                        .map(|n| fixture_member(&format!("old-{n}"), (n > 0).then_some("old-0")))
                        .collect(),
                    1,
                ),
            );
        }
        let (answer, records) = crate::diagnostics::capture(|| ending.end(false));
        assert_eq!(answer.unwrap()["conversation"], "none");
        assert!(
            records
                .iter()
                .any(|record| record["kind"] == "session_archive.eviction_failed")
        );
        let archive = ending.archive();
        assert_eq!(archive.len(), 1);
        assert_eq!(archive[0].members.len(), MAX_ARCHIVED_SESSIONS);
        assert_eq!(client.deletes_for_test().len(), if full { 64 } else { 0 });
    }
}

/// Only when every archived session is busy, here being resumed, does the
/// archive keep nothing: the pane still closes, which is what the end is for,
/// and the answer and the diagnostic log both say the conversation was not
/// kept.
#[test]
fn an_archive_full_of_busy_sessions_closes_the_pane_and_says_the_conversation_was_not_kept() {
    let ending = ending();
    let members = (0..crate::session_archive::MAX_ARCHIVED_SESSIONS)
        .map(|n| {
            crate::session_archive::fixture_member(&format!("old-{n}"), (n > 0).then_some("old-0"))
        })
        .collect();
    let mut resuming = crate::session_archive::fixture_record(members, 1);
    resuming.members[0].resume = crate::session_archive::Resume::Queued { front: true };
    ending
        .runtime
        .lock()
        .unwrap()
        .snapshot
        .ui_state
        .session_archive
        .admit(
            crate::session_archive::ArchiveId::new().unwrap(),
            resuming,
            &|_| false,
            &|_| false,
        )
        .unwrap();
    let (answer, records) = crate::diagnostics::capture(|| ending.end(false));
    let answer = answer.unwrap();
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["conversation"], "archive_full");
    assert!(ending.open().is_empty());
    assert_eq!(
        ending.archive().len(),
        1,
        "nothing being resumed was evicted"
    );
    assert!(
        records
            .iter()
            .any(|record| record["kind"] == "agent.end_not_archived"
                && record["agent_id"] == "agent-2"
                && record["reason"] == "archive_full"
                && record["pane_id"] == DEVICE_PANE),
        "{records:?}"
    );
}

/// An agent of this machine ended right after its first turn, before the
/// label reader confirmed its session file, still has its conversation kept:
/// the session it registered with is the one its row shows.
#[test]
fn an_agent_ended_before_its_session_file_was_confirmed_keeps_its_conversation() {
    use super::tree_close::{EVERY, tree_catalog, tree_payload, tree_runtime};
    let mut runtime = tree_runtime(&[]);
    let mut payload = tree_payload(&EVERY, &[]);
    for agent in &mut payload.agents {
        let session = format!("s-{}", agent.pane_id.as_deref().unwrap().replace(':', "-"));
        agent.agent_session = Some(crate::sidebar::SessionAgentSessionPayload {
            kind: "id".into(),
            value: session.clone(),
        });
        agent.lineage_session = crate::engine::tokens::session_digest(&session);
    }
    runtime.ingest_session_with_catalog(Ok(payload), Some(tree_catalog()));
    let row = |pane: &str| {
        runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|row| row.pane_id == pane)
            .unwrap()
            .clone()
    };
    assert!(row("w1:p2").row_facts.is_none(), "no file confirmed yet");
    let registered = crate::engine::tokens::session_digest("s-w1-p2");
    let crate::runtime::session_archive::EndPlan::Own(Ok(ended)) =
        runtime.end_pane_plan("w1:p2", registered.as_deref())
    else {
        panic!("the conversation is kept");
    };
    assert_eq!(ended.member.native_session_id, "s-w1-p2");
    assert_eq!(ended.member.source_reference, None);
}

/// #676 on this machine: the worker's pane closes and its conversation waits
/// under 보관됨 for 이어가기, though the label reader never confirmed its
/// session file (its row carries no reference-proven facts): the session it
/// registered with proves it.
#[test]
fn ending_an_agent_of_this_machine_closes_its_pane_and_keeps_its_conversation() {
    let ending = ending_here();
    let answer = ending.end(false).unwrap();
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["conversation"], "archived");
    assert!(ending.worker_ended());
    assert!(ending.open().is_empty(), "the worker's pane closed");
    let [record] = ending.archive().try_into().expect("one archived session");
    let member = record.root();
    assert_eq!(
        (
            member.machine.as_str(),
            member.pane_id.as_str(),
            member.native_session_id.as_str(),
            member.source_reference.as_ref(),
        ),
        (crate::node::TEST_NODE, ending.pane, SESSION, None)
    );
    let mut runtime = ending.runtime.lock().unwrap();
    let member = |runtime: &Runtime| {
        let archive = &runtime.snapshot.ui_state.session_archive;
        let record = archive.records.values().next().expect("still archived");
        record.root().clone()
    };
    runtime.advance_session_archive();
    assert!(!member(&runtime).closed, "still listed until the next read");
    show_here(&mut runtime, None);
    runtime.advance_session_archive();
    assert!(member(&runtime).closed, "its pane left the listing");
    let rows = &runtime.snapshot.navigator.archived_sessions;
    assert!(rows.len() == 1 && rows[0].listed, "under 보관됨: {rows:?}");
    let (_, records) = crate::diagnostics::capture(|| show_here(&mut runtime, Some(SESSION)));
    assert!(
        records
            .iter()
            .any(|record| record["kind"] == "session_archive.resumed"),
        "{records:?}"
    );
    runtime.advance_session_archive();
    assert!(runtime.snapshot.ui_state.session_archive.records.is_empty());
}

/// A close the engine refused with the pane still running leaves no record
/// under 보관됨: the conversation was archived before the close and is taken
/// back, since it runs on in that pane.
#[test]
fn a_refused_close_of_this_machine_takes_its_archived_conversation_back() {
    let ending = ending_here();
    ending.panes.lock().unwrap().close_refused = true;
    let (refusal, records) = crate::diagnostics::capture(|| ending.end(false));
    assert_eq!(refusal, Err("pane_close_failed".to_owned()));
    assert_eq!(ending.open(), [ending.engine_pane]);
    assert!(ending.archive().is_empty());
    let kinds = records
        .iter()
        .filter_map(|record| record["kind"].as_str())
        .collect::<Vec<_>>();
    assert!(
        kinds.contains(&"session_archive.agent_ended")
            && kinds.contains(&"session_archive.agent_end_withdrawn"),
        "{kinds:?}"
    );
}

/// The device's project `PATH`, registered, with its linked worktree
/// `WORKTREE` as the device's helper lists them.
fn list_worktrees(runtime: &mut Runtime) {
    use crate::model::{ProjectWorktreesSnapshot, WorkspaceRegistration, WorktreeSnapshot};
    runtime
        .snapshot
        .ui_state
        .workspace_registrations
        .push(WorkspaceRegistration {
            primary_checkout_id: None,
            id: crate::device_catalog::project_id(DEVICE, std::path::Path::new(PATH)),
            label: "repo".into(),
            path: PATH.into(),
            device_id: DEVICE.into(),
            pinned: false,
        });
    runtime.device_facts.insert(
        DEVICE.into(),
        crate::device_catalog::DeviceFacts {
            facts: [(
                PATH.to_owned(),
                crate::device_catalog::Fact::Known(hide_project::ProjectFacts {
                    root: PATH.into(),
                    checkout_root: PATH.into(),
                    kind: hide_project::ProjectKind::Git,
                    branch: Some("main".into()),
                    linked_worktree: false,
                }),
            )]
            .into(),
            ..Default::default()
        },
    );
    runtime.device_worktrees.insert(
        DEVICE.into(),
        crate::device_catalog::DeviceWorktrees {
            projects: [(
                PATH.to_owned(),
                ProjectWorktreesSnapshot {
                    root_path: PATH.into(),
                    worktrees: [(PATH, "main", true), (WORKTREE, "worker", false)]
                        .into_iter()
                        .map(|(path, branch, is_main)| WorktreeSnapshot {
                            path: path.into(),
                            branch: Some(branch.into()),
                            is_main,
                            ..WorktreeSnapshot::default()
                        })
                        .collect(),
                    ..ProjectWorktreesSnapshot::default()
                },
            )]
            .into(),
            ..Default::default()
        },
    );
}

/// A device worker in a linked worktree, as a mission worker runs: its end
/// closes the worktree's only tab, and the worktree stays one of the
/// device's checkouts, as a worktree of this machine does, so 이어가기 starts
/// the same conversation in that worktree's project on the device instead
/// of refusing it as a checkout the device does not list. (The start itself
/// needs the device's helper, which this fixture does not have.)
#[test]
fn an_agent_ended_in_a_device_worktree_resumes_in_that_worktree() {
    let ending = ending();
    {
        let mut runtime = ending.runtime.lock().unwrap();
        list_worktrees(&mut runtime);
        show_at(&mut runtime, WORKTREE, Some(SESSION));
    }
    let answer = ending.end(false).unwrap();
    assert_eq!(
        (answer["pane"].as_str(), answer["conversation"].as_str()),
        (Some("closed"), Some("archived"))
    );
    let [record] = ending.archive().try_into().expect("one archived session");
    assert_eq!(record.root().checkout_path, WORKTREE);
    let id = ending
        .runtime
        .lock()
        .unwrap()
        .snapshot
        .ui_state
        .session_archive
        .records
        .keys()
        .next()
        .unwrap()
        .as_str()
        .to_owned();
    {
        let mut runtime = ending.runtime.lock().unwrap();
        show_at(&mut runtime, WORKTREE, None);
        runtime.advance_session_archive();
        let checkouts = runtime
            .snapshot
            .status
            .remote
            .iter()
            .filter_map(|remote| remote.session.as_ref())
            .flat_map(|session| &session.workspaces)
            .flat_map(|project| &project.checkouts)
            .map(|checkout| (checkout.path.as_str(), checkout.tabs.len()))
            .collect::<Vec<_>>();
        assert!(
            checkouts.contains(&(WORKTREE, 0)),
            "the worktree with no tab is still listed: {checkouts:?}"
        );
        let event = serde_json::to_vec(&json!({
            "schema_version": crate::model::SCHEMA_VERSION, "kind": "archive_resume",
            "payload": {"archive_id": id},
        }))
        .unwrap();
        runtime.dispatch_json(&event);
        let operation = runtime
            .snapshot
            .task_operation
            .clone()
            .unwrap_or_else(|| panic!("no start: {:?}", runtime.snapshot.status.last_error));
        assert_eq!(
            (
                operation.device_id.as_deref(),
                operation.repository_root.as_deref()
            ),
            (Some(DEVICE), Some(PATH))
        );
        let launch = runtime.task_agent_launch.clone().unwrap();
        assert!(
            launch.args.iter().any(|arg| arg == SESSION),
            "{:?}",
            launch.args
        );
    }
}

/// What the engine and label reader report for the worker pane in one test.
struct WorkerRow<'a> {
    kind: &'a str,
    /// The engine's `agent_session` (`("id" | "path", value)`), or `None` when
    /// the pane runs an agent that has not reported a session yet.
    reported: Option<(&'a str, &'a str)>,
    /// Label-reader proof `(native_session_id, (ref_kind, ref_value))` once
    /// confirmed.
    proven: Option<(&'a str, (&'a str, &'a str))>,
    telemetry_stale: bool,
}

fn show_here_row(runtime: &mut Runtime, worker: Option<&WorkerRow<'_>>) {
    use super::tree_close::{tree_catalog, tree_payload};
    let present: &[&str] = match worker {
        Some(_) => &[HERE_CALLER, HERE_PANE],
        None => &[HERE_CALLER],
    };
    let mut payload = tree_payload(present, &[]);
    for agent in &mut payload.agents {
        if agent.pane_id.as_deref() == Some(HERE_CALLER) {
            agent.agent = Some("codex".into());
            agent.agent_session = Some(crate::sidebar::SessionAgentSessionPayload {
                kind: "id".into(),
                value: "native-parent".into(),
            });
            agent.lineage_session = crate::engine::tokens::session_digest("native-parent");
        } else if let Some(spec) = worker {
            agent.agent = Some(spec.kind.into());
            agent.agent_session =
                spec.reported
                    .map(|(kind, value)| crate::sidebar::SessionAgentSessionPayload {
                        kind: kind.into(),
                        value: value.into(),
                    });
            agent.lineage_session = spec
                .reported
                .and_then(|(_, value)| crate::engine::tokens::session_digest(value));
            agent.facts = spec.proven.map(|(native_id, (ref_kind, ref_value))| {
                crate::request_view::RowFacts {
                    native_session_id: Some(native_id.into()),
                    native_reference: Some(crate::sidebar::SessionAgentSessionPayload {
                        kind: ref_kind.into(),
                        value: ref_value.into(),
                    }),
                    ..Default::default()
                }
            });
            agent.telemetry_stale = spec.telemetry_stale;
        }
    }
    runtime.ingest_session_with_catalog(Ok(payload.clone()), Some(tree_catalog()));
    runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
}

fn show_remote_row(runtime: &mut Runtime, worker: Option<&WorkerRow<'_>>) {
    let tabs: &[(&str, &str)] = match worker {
        Some(_) => &[(DEVICE_PANE, PATH)],
        None => &[],
    };
    let mut reported = session(vec![engine_workspace(DEVICE, "w1", PATH, tabs)]);
    if let Some(spec) = worker {
        let mut payload: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [{
                "id": PANE,
                "pane_id": PANE,
                "agent": spec.kind,
                "agent_status": "idle",
                "state_change_seq": 1,
                "cwd": PATH,
            }]
        }))
        .unwrap();
        let agent = &mut payload.agents[0];
        agent.agent_session =
            spec.reported
                .map(|(kind, value)| crate::sidebar::SessionAgentSessionPayload {
                    kind: kind.into(),
                    value: value.into(),
                });
        agent.lineage_session = spec
            .reported
            .and_then(|(_, value)| crate::engine::tokens::session_digest(value));
        agent.facts =
            spec.proven.map(
                |(native_id, (ref_kind, ref_value))| crate::request_view::RowFacts {
                    native_session_id: Some(native_id.into()),
                    native_reference: Some(crate::sidebar::SessionAgentSessionPayload {
                        kind: ref_kind.into(),
                        value: ref_value.into(),
                    }),
                    ..Default::default()
                },
            );
        agent.telemetry_stale = spec.telemetry_stale;
        reported.agents = project_agents(payload).agents;
    }
    runtime.ingest_remote_session(DEVICE, Ok(reported));
}

/// Registers caller `agent-1` and worker `agent-2` on this machine, with the
/// worker registered under `registered_session` (the engine's reported session
/// value — an id or a file path) and showing `row` in `HERE_PANE`.
fn ending_here_kind(kind: &str, registered_session: &str, row: &WorkerRow<'_>) -> Ending {
    let turn = crate::coordination::SPAWN_TURN
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let (runtime, mut actor, _, path) = fixture(root.path());
    actor.pane_id = HERE_CALLER.into();
    actor.session = crate::engine::tokens::session_digest("native-parent");
    let panes = Arc::new(Mutex::new(Panes {
        open: vec![(HERE_PANE.to_owned(), TERMINAL.to_owned())],
        close_refused: false,
    }));
    let fake = pane_engine(panes.clone());
    {
        let mut guard = runtime.lock().unwrap();
        guard.restore_hint_pending = false;
        guard.live = Some(fake.live());
        show_here_row(&mut guard, Some(row));
    }
    let worker = Actor {
        pane_id: HERE_PANE.into(),
        name: "worker".into(),
        kind: kind.into(),
        device_id: crate::node::TEST_NODE.into(),
        session: crate::engine::tokens::session_digest(registered_session),
    };
    registered(
        (HERE_PANE, HERE_PANE),
        turn,
        root,
        runtime,
        actor,
        (HERE_CALLER, worker, HERE_PANE, registered_session),
        (panes, fake),
        path,
    )
}

/// Registers caller `agent-1` on this machine and worker `agent-2` on `DEVICE`,
/// with the worker registered under `registered_session` and showing `row`.
fn ending_remote_kind(kind: &str, registered_session: &str, row: &WorkerRow<'_>) -> Ending {
    let turn = crate::coordination::SPAWN_TURN
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let (runtime, mut actor, _, path) = fixture(root.path());
    actor.session = crate::engine::tokens::session_digest("native-parent");
    let caller: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
        {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working",
            "state_change_seq":1,"lineage_session":actor.session},
    ]}))
    .unwrap();
    runtime
        .lock()
        .unwrap()
        .observe_delivery_laid(crate::node::TEST_NODE, &caller, None, None);
    let panes = Arc::new(Mutex::new(Panes {
        open: vec![(DEVICE_PANE.to_owned(), TERMINAL.to_owned())],
        close_refused: false,
    }));
    let fake = pane_engine(panes.clone());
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
        guard.install_remote_control(RemoteControlContext::new(
            DEVICE,
            fake.engine(),
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
        ));
        show_remote_row(&mut guard, Some(row));
    }
    let worker = Actor {
        pane_id: PANE.into(),
        name: "worker".into(),
        kind: kind.into(),
        device_id: DEVICE.into(),
        session: crate::engine::tokens::session_digest(registered_session),
    };
    registered(
        (PANE, DEVICE_PANE),
        turn,
        root,
        runtime,
        actor,
        ("sender", worker, DEVICE_PANE, registered_session),
        (panes, fake),
        path,
    )
}

/// with-hide/hide#3714: an omp agent registers with its session file path while
/// the label reader proves the header id. `hide agent end` compares like with
/// like (engine session digest with engine session digest), closing the pane on
/// both this machine and a connected device, archiving when proven and still
/// closing when the label reader has not confirmed the file yet.
#[test]
fn ending_an_omp_agent_closes_its_pane_and_archives_its_proven_conversation() {
    let session_path = "/srv/home/.omp/agent/sessions/--srv-repo--/2026-12-07_omp-header-1.jsonl";
    let proven_row = WorkerRow {
        kind: "omp",
        reported: Some(("path", session_path)),
        proven: Some(("omp-header-1", ("path", session_path))),
        telemetry_stale: false,
    };
    for remote in [false, true] {
        let ending = if remote {
            ending_remote_kind("omp", session_path, &proven_row)
        } else {
            ending_here_kind("omp", session_path, &proven_row)
        };
        let (answer, records) = crate::diagnostics::capture(|| ending.end(false));
        let answer = answer.unwrap();
        assert_eq!(answer["pane"], "closed");
        assert_eq!(answer["conversation"], "archived");
        assert!(ending.worker_ended());
        assert!(ending.open().is_empty(), "the omp pane closed");
        assert_eq!(ending.closes(), 1);
        assert!(
            records
                .iter()
                .any(|record| record["kind"] == "agent.end_pane" && record["outcome"] == "closed"),
            "{records:?}"
        );
        let [record] = ending.archive().try_into().expect("one archived session");
        let member = record.root();
        assert_eq!(member.kind, "omp");
        assert_eq!(member.native_session_id, "omp-header-1");
        assert_eq!(
            member
                .source_reference
                .as_ref()
                .map(|r| (r.kind.as_str(), r.value.as_str())),
            Some(("path", session_path))
        );
    }

    // Before the label reader confirms the file, `row.session_id` is None, but
    // the engine session still matches the registration so the pane closes.
    let unproven_row = WorkerRow {
        kind: "omp",
        reported: Some(("path", session_path)),
        proven: None,
        telemetry_stale: false,
    };
    let ending = ending_here_kind("omp", session_path, &unproven_row);
    assert!(
        ending
            .runtime
            .lock()
            .unwrap()
            .snapshot
            .navigator
            .agents
            .iter()
            .any(|row| row.pane_id == HERE_PANE && row.session_id.is_none()),
        "unproven omp row carries no native session id yet"
    );
    let (answer, records) = crate::diagnostics::capture(|| ending.end(false));
    let answer = answer.unwrap();
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["conversation"], "none");
    assert!(ending.open().is_empty());
    assert!(
        records
            .iter()
            .any(|record| record["kind"] == "agent.end_pane"
                && record["outcome"] == "closed"
                && record["reason"] == "session_unknown"),
        "{records:?}"
    );
}

/// with-hide/hide#3714: a Pi agent registers with its session file path while
/// the label reader proves the header id. Ending it closes its pane and keeps
/// its proven conversation for 이어가기.
#[test]
fn ending_a_pi_agent_closes_its_pane_and_archives_its_proven_conversation() {
    let session_path = "/srv/home/.pi/agent/sessions/--srv-repo--/2026-12-07_pi-header-1.jsonl";
    let proven_row = WorkerRow {
        kind: "pi",
        reported: Some(("path", session_path)),
        proven: Some(("pi-header-1", ("path", session_path))),
        telemetry_stale: false,
    };
    let ending = ending_here_kind("pi", session_path, &proven_row);
    let answer = ending.end(false).unwrap();
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["conversation"], "archived");
    assert!(ending.worker_ended());
    assert!(ending.open().is_empty(), "the Pi pane closed");
    assert_eq!(ending.closes(), 1);
    let [record] = ending.archive().try_into().expect("one archived session");
    let member = record.root();
    assert_eq!(member.kind, "pi");
    assert_eq!(member.native_session_id, "pi-header-1");
    assert_eq!(
        member
            .source_reference
            .as_ref()
            .map(|r| (r.kind.as_str(), r.value.as_str())),
        Some(("path", session_path))
    );
    drop(ending);

    let unproven_row = WorkerRow {
        kind: "pi",
        reported: Some(("path", session_path)),
        proven: None,
        telemetry_stale: false,
    };
    let ending = ending_here_kind("pi", session_path, &unproven_row);
    let answer = ending.end(false).unwrap();
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["conversation"], "none");
    assert!(ending.open().is_empty());
}

/// with-hide/hide#3714: Grok requires native file proof, so before the label
/// reader confirms its file `row.session_id` is None, and when its engine
/// reference is a path its proven `native_session_id` is the summary id. Both
/// close the pane; once proven, the conversation is archived with its path
/// reference.
#[test]
fn ending_a_grok_agent_closes_its_pane_before_and_after_file_proof() {
    let updates_path = "/srv/home/.grok/sessions/%2Fsrv%2Frepo/grok-session-1/updates.jsonl";

    // Path reference + proven summary id (path vs id mismatch before the fix).
    let path_row = WorkerRow {
        kind: "grok",
        reported: Some(("path", updates_path)),
        proven: Some(("grok-session-1", ("path", updates_path))),
        telemetry_stale: false,
    };
    let ending = ending_here_kind("grok", updates_path, &path_row);
    let answer = ending.end(false).unwrap();
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["conversation"], "archived");
    assert!(ending.open().is_empty(), "the Grok path-kind pane closed");
    let [record] = ending.archive().try_into().expect("one archived session");
    assert_eq!(record.root().kind, "grok");
    assert_eq!(record.root().native_session_id, "grok-session-1");
    drop(ending);

    // Id reference before label proof (`row.session_id` is None before the fix).
    let unproven_id_row = WorkerRow {
        kind: "grok",
        reported: Some(("id", "grok-session-2")),
        proven: None,
        telemetry_stale: false,
    };
    let ending = ending_here_kind("grok", "grok-session-2", &unproven_id_row);
    let answer = ending.end(false).unwrap();
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["conversation"], "none");
    assert!(ending.open().is_empty(), "unproven Grok pane closed");
    drop(ending);

    // Id reference after label proof (`native_reference` is the updates.jsonl
    // path while registration stores the id digest).
    let proven_id_row = WorkerRow {
        kind: "grok",
        reported: Some(("id", "grok-session-3")),
        proven: Some((
            "grok-session-3",
            (
                "path",
                "/srv/home/.grok/sessions/%2Fsrv%2Frepo/grok-session-3/updates.jsonl",
            ),
        )),
        telemetry_stale: false,
    };
    let ending = ending_here_kind("grok", "grok-session-3", &proven_id_row);
    let answer = ending.end(false).unwrap();
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["conversation"], "archived");
    assert!(ending.open().is_empty());
}

/// Claude Code ends keep their existing close, archive and other-conversation
/// protection unchanged (beside the Codex CLI tests above).
#[test]
fn ending_a_claude_code_agent_closes_its_pane_and_leaves_another_conversation_open() {
    let claude_row = WorkerRow {
        kind: "claude",
        reported: Some(("id", "claude-native-1")),
        proven: None,
        telemetry_stale: false,
    };
    let ending = ending_here_kind("claude", "claude-native-1", &claude_row);
    let answer = ending.end(false).unwrap();
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["conversation"], "archived");
    assert!(ending.open().is_empty());
    drop(ending);

    let ending = ending_here_kind("claude", "claude-native-1", &claude_row);
    let other_row = WorkerRow {
        kind: "claude",
        reported: Some(("id", "claude-native-2")),
        proven: None,
        telemetry_stale: false,
    };
    show_here_row(&mut ending.runtime.lock().unwrap(), Some(&other_row));
    let answer = ending.end(false).unwrap();
    assert_eq!(answer["pane"], "other_agent");
    assert_eq!(ending.open(), [HERE_PANE]);
    assert_eq!(ending.closes(), 0);
}

/// A path-kind pane that genuinely hosts another conversation (another omp
/// file or another runtime altogether) stays open and keeps its process.
#[test]
fn a_path_kind_pane_running_another_conversation_keeps_its_process() {
    let original = "/srv/home/.omp/agent/sessions/--srv-repo--/2026-12-07_omp-a.jsonl";
    let replacement = "/srv/home/.omp/agent/sessions/--srv-repo--/2026-12-07_omp-b.jsonl";
    let initial = WorkerRow {
        kind: "omp",
        reported: Some(("path", original)),
        proven: Some(("omp-a", ("path", original))),
        telemetry_stale: false,
    };
    for intruder in [
        WorkerRow {
            kind: "omp",
            reported: Some(("path", replacement)),
            proven: Some(("omp-b", ("path", replacement))),
            telemetry_stale: false,
        },
        WorkerRow {
            kind: "omp",
            reported: Some(("path", replacement)),
            proven: None,
            telemetry_stale: false,
        },
        WorkerRow {
            kind: "claude",
            reported: Some(("id", "claude-takeover")),
            proven: None,
            telemetry_stale: false,
        },
    ] {
        let ending = ending_here_kind("omp", original, &initial);
        show_here_row(&mut ending.runtime.lock().unwrap(), Some(&intruder));
        let (answer, records) = crate::diagnostics::capture(|| ending.end(false));
        let answer = answer.unwrap();
        assert_eq!(answer["pane"], "other_agent");
        assert_eq!(answer["conversation"], "none");
        assert_eq!(ending.open(), [HERE_PANE], "other conversation kept alive");
        assert_eq!(ending.closes(), 0);
        assert!(ending.archive().is_empty());
        assert!(
            records
                .iter()
                .any(|record| record["kind"] == "agent.end_pane"
                    && record["outcome"] == "left"
                    && record["reason"] == "other_conversation"),
            "{records:?}"
        );
    }
}

/// When an agent shows in the pane but Hide cannot tell whose conversation it
/// runs (no session reported on the row yet, stale telemetry, or a registration
/// without a session), `hide agent end` refuses with `pane_close_failed`
/// instead of answering `runtime: ended`, leaves the pane running, and closes
/// it when run again once the conversation is known.
#[test]
fn an_undecidable_pane_refuses_instead_of_answering_ended_and_closes_once_known() {
    let session_path = "/srv/home/.omp/agent/sessions/--srv-repo--/2026-12-07_omp-u.jsonl";
    let unknown_row = WorkerRow {
        kind: "omp",
        reported: None,
        proven: None,
        telemetry_stale: false,
    };
    let ending = ending_here_kind("omp", session_path, &unknown_row);
    let (refusal, records) = crate::diagnostics::capture(|| ending.end(false));
    assert_eq!(refusal, Err("pane_close_failed".to_owned()));
    assert_eq!(ending.open(), [HERE_PANE], "undecidable pane left open");
    assert_eq!(ending.closes(), 0);
    assert!(ending.archive().is_empty());
    assert!(
        records
            .iter()
            .any(|record| record["kind"] == "agent.end_pane"
                && record["outcome"] == "left"
                && record["reason"] == "conversation_unknown"),
        "{records:?}"
    );
    assert!(
        records
            .iter()
            .any(|record| record["kind"] == "agent.end_pane_failed"
                && record["detail"] == "conversation_unknown"),
        "{records:?}"
    );

    // Once the pane's session is reported, running the same command closes it.
    let known_row = WorkerRow {
        kind: "omp",
        reported: Some(("path", session_path)),
        proven: Some(("omp-u", ("path", session_path))),
        telemetry_stale: false,
    };
    show_here_row(&mut ending.runtime.lock().unwrap(), Some(&known_row));
    let answer = ending.end(false).unwrap();
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["conversation"], "archived");
    assert!(ending.open().is_empty());
    drop(ending);

    // Stale telemetry is undecidable even when the stale row carried a match.
    let stale_row = WorkerRow {
        kind: "omp",
        reported: Some(("path", session_path)),
        proven: Some(("omp-u", ("path", session_path))),
        telemetry_stale: true,
    };
    let ending = ending_here_kind("omp", session_path, &stale_row);
    assert_eq!(ending.end(false), Err("pane_close_failed".to_owned()));
    assert_eq!(ending.open(), [HERE_PANE]);
    assert_eq!(ending.closes(), 0);

    // A missing registration session never matches a missing or present row.
    {
        let mut runtime = ending.runtime.lock().unwrap();
        show_here_row(&mut runtime, Some(&unknown_row));
        assert!(matches!(
            runtime.end_pane_plan(HERE_PANE, None),
            crate::runtime::session_archive::EndPlan::Unknown
        ));
        show_here_row(&mut runtime, Some(&known_row));
        assert!(matches!(
            runtime.end_pane_plan(HERE_PANE, None),
            crate::runtime::session_archive::EndPlan::Unknown
        ));
    }
}

/// A path-kind (`omp`) agent put to sleep keeps its engine-session digest on
/// its sleep record so both `asleep_route` (letter wake / sleeping life) and
/// `hide agent end` still recognize the sleeping pane as its own conversation.
#[test]
fn ending_and_routing_a_sleeping_omp_agent_recognizes_its_engine_session() {
    let session_path = "/tmp/home/.omp/agent/sessions/--repo--/2026-12-07_omp-sleep.jsonl";
    let row = WorkerRow {
        kind: "omp",
        reported: Some(("path", session_path)),
        proven: Some(("omp-sleep-uuid", ("path", session_path))),
        telemetry_stale: false,
    };
    let ending = ending_here_kind("omp", session_path, &row);
    {
        let mut runtime = ending.runtime.lock().unwrap();
        let live_row = runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|agent| agent.pane_id == HERE_PANE)
            .cloned()
            .expect("the live omp row");
        assert_eq!(live_row.session_id.as_deref(), Some("omp-sleep-uuid"));
        let mut slept =
            crate::agent_sleep::SleepRecord::ending(&live_row, Some(WORKTREE.into()), 1_000)
                .expect("proven omp row sleeps");
        slept.server_mark = runtime.read_mark(runtime.node.as_str());
        slept.ended_seq = live_row.state_change_seq;
        slept.phase = crate::agent_sleep::SleepPhase::Sleeping;
        runtime
            .snapshot
            .ui_state
            .agent_sleep
            .records
            .insert(HERE_PANE.into(), slept);
        // Re-ingest so the sleeping row is projected from `SleepRecord::payload`.
        show_here_row(&mut runtime, Some(&row));
        let sleeping_row = runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|agent| agent.pane_id == HERE_PANE)
            .expect("the sleeping omp row");
        assert!(sleeping_row.sleep.is_some());

        let worker_actor = Actor {
            pane_id: HERE_PANE.into(),
            name: "worker".into(),
            kind: "omp".into(),
            device_id: crate::node::TEST_NODE.into(),
            session: crate::engine::tokens::session_digest(session_path),
        };
        assert_eq!(
            runtime.asleep_route(&worker_actor),
            Some((
                crate::runtime::agent_sleep::letters::Route::Pane(HERE_PANE.into()),
                crate::runtime::agent_sleep::letters::Stage::Sleeping,
            )),
            "asleep_route must match a sleeping path-kind agent by its engine session digest"
        );
    }

    let answer = ending.end(false).unwrap();
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["runtime"], "ended");
    assert!(ending.open().is_empty(), "the sleeping omp pane closed");
}

/// An ended path-kind (`omp`) mission worker's archived record holds its
/// label-proven header UUID in `native_session_id` and its engine file path in
/// `source_reference`, while its ended ledger registration holds the digest of
/// the file path. Archive eviction past the cap keeps that record pinned while
/// the mission stays open.
#[test]
fn an_ended_omp_mission_workers_archive_record_stays_pinned_during_eviction() {
    use crate::session_archive::{
        ArchiveId, MAX_ARCHIVED_SESSIONS, fixture_member, fixture_record,
    };
    let ending = ending_here();
    let client = crate::links::worker::LinkClient::full_mailbox_for_test();
    let omp_path = "/tmp/home/.omp/agent/sessions/--repo--/2026-12-07_omp-mission.jsonl";
    let (pinned_id, unpinned_id) = (ArchiveId::new().unwrap(), ArchiveId::new().unwrap());
    {
        // Add an ended omp mission worker registration to the ledger whose
        // `actor.session` is the digest of the file path.
        let mut state = store::load(&ending.path).unwrap();
        let omp_actor = Actor {
            pane_id: "w1:p9".into(),
            name: "mission-omp".into(),
            kind: "omp".into(),
            device_id: crate::node::TEST_NODE.into(),
            session: crate::engine::tokens::session_digest(omp_path),
        };
        state.agents.push(AgentRecord {
            id: "agent-99".into(),
            name: Some("mission-omp".into()),
            machine: crate::node::TEST_NODE.into(),
            host_scope: crate::node::TEST_NODE.into(),
            native_machine: format!("machine-{}", crate::node::TEST_NODE),
            session: omp_path.into(),
            instance: "w1:p9".into(),
            pane: "w1:p9".into(),
            terminal_id: Some("terminal-p9".into()),
            parent: Some("agent-1".into()),
            origin: None,
            project: None,
            actor: omp_actor,
            ended: true,
            forked: false,
            successor: None,
            end: None,
            said_at: None,
            child_turn: None,
        });
        store::save(&ending.path, &state).unwrap();

        let mut runtime = ending.runtime.lock().unwrap();
        runtime.publish_delivery(Arc::new(store::load(&ending.path).unwrap()), false);
        runtime.links_work.client = Some(client.clone());

        // Open mission referencing `agent-99`.
        let open_mission: crate::missions::Mission = serde_json::from_value(json!({
            "id": "mission-omp-pin",
            "title": "Keep omp worker pinned",
            "project": super::tree_close::A,
            "device_id": crate::node::TEST_NODE,
            "conductor": {"actor": ending.actor, "agent_id": "agent-1"},
            "status": "running",
            "scope": "pr",
            "cap": 4,
            "created_at_unix_ms": 1,
            "updated_at_unix_ms": 1,
            "nodes": [{
                "key": "fix",
                "title": "Fix",
                "kind": "change",
                "status": "working",
                "agent_id": "agent-99",
                "criteria": []
            }]
        }))
        .unwrap();
        runtime.missions.book.missions.push(open_mission);

        // Fill archive to capacity: oldest record (since=1) is the ended omp
        // mission worker (registration: None, native_session_id: header UUID,
        // source_reference: file path); newer record (since=2) is unpinned.
        let mut pinned_member = fixture_member("omp-mission-header-uuid", None);
        pinned_member.machine = crate::node::TEST_NODE.into();
        pinned_member.agent_kind = "omp".into();
        pinned_member.registration = None;
        pinned_member.source_reference = Some(crate::sidebar::SessionAgentSessionPayload {
            kind: "path".into(),
            value: omp_path.into(),
        });
        let unpinned_members = (1..MAX_ARCHIVED_SESSIONS)
            .map(|n| fixture_member(&format!("unpinned-{n}"), (n > 1).then_some("unpinned-1")))
            .collect();
        let archive = &mut runtime.snapshot.ui_state.session_archive;
        archive
            .admit(
                pinned_id.clone(),
                fixture_record(vec![pinned_member], 1),
                &|_| false,
                &|_| false,
            )
            .unwrap();
        archive
            .admit(
                unpinned_id.clone(),
                fixture_record(unpinned_members, 2),
                &|_| false,
                &|_| false,
            )
            .unwrap();
        assert_eq!(archive.count(), MAX_ARCHIVED_SESSIONS);
    }

    let answer = ending.end(false).unwrap();
    assert_eq!(answer["pane"], "closed");
    assert_eq!(answer["conversation"], "archived");

    let runtime = ending.runtime.lock().unwrap();
    let records = &runtime.snapshot.ui_state.session_archive.records;
    assert!(
        records.contains_key(&pinned_id),
        "ended omp mission worker record must remain pinned through eviction"
    );
    assert!(
        !records.contains_key(&unpinned_id),
        "newer unpinned record should be evicted in its place"
    );
}

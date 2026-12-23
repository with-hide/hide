//! Creation/close interleavings at the engine's publication and placement boundaries.
use super::*;
use crate::coordination::{AgentRecord, Command, Mutation, apply};
use crate::delivery::{Actor, ledger::Ledger};
use std::sync::mpsc::{Receiver, Sender, channel};

const BOUND: Duration = Duration::from_secs(5);
type Barrier = (Sender<()>, Receiver<()>);

/// The real spawn-ledger mutations, with a barrier before Place commits.
struct Placement {
    ledger: Mutex<Ledger>,
    actor: Actor,
    spawn: String,
    hold: Mutex<Option<Barrier>>,
    calls: Mutex<(usize, usize)>,
}

impl Placement {
    fn new(parent: &str) -> Arc<Self> {
        let actor = Actor {
            pane_id: parent.into(),
            name: "parent".into(),
            kind: "codex".into(),
            device_id: "local".into(),
            session: crate::engine::tokens::session_digest("session"),
        };
        let mut ledger = Ledger::default();
        let parent = apply(
            &mut ledger,
            &actor,
            &Mutation::Register {
                record: AgentRecord {
                    id: String::new(),
                    name: Some("parent".into()),
                    machine: "local".into(),
                    host_scope: "fixture".into(),
                    native_machine: "fixture".into(),
                    session: "session".into(),
                    instance: "terminal-parent".into(),
                    pane: parent.into(),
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
        .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let spawn = apply(
            &mut ledger,
            &actor,
            &Mutation::Reserve {
                parent,
                command: Command::Spawn {
                    pick: None,
                    mission: None,
                    plan_node: None,
                    plan: None,
                    parent: Some("here".into()),
                    machine: None,
                    name: "worker".into(),
                    intent: "creation-race".into(),
                    kind: "codex".into(),
                    repo: Some("/fixture".into()),
                    branch: Some("topic".into()),
                    path: None,
                    args: vec![],
                    launch: Default::default(),
                    task: None,
                    brief: None,
                    beside: false,
                    profile: None,
                },
            },
            2,
        )
        .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        Arc::new(Self {
            ledger: Mutex::new(ledger),
            actor,
            spawn,
            hold: Mutex::new(None),
            calls: Mutex::new((0, 0)),
        })
    }

    fn pane(&self) -> Option<String> {
        self.ledger.lock().unwrap().spawns[0].pane.clone()
    }
}

struct Place(Arc<Placement>);
impl crate::engine::Placement for Place {
    fn place(&self, pane: &str) -> Result<(), EngineError> {
        let hold = self.0.hold.lock().unwrap().take();
        if let Some((entered, release)) = hold {
            entered.send(()).unwrap();
            release.recv_timeout(BOUND).unwrap();
        }
        apply(
            &mut self.0.ledger.lock().unwrap(),
            &self.0.actor,
            &Mutation::Place {
                id: self.0.spawn.clone(),
                pane: pane.into(),
            },
            3,
        )
        .unwrap();
        self.0.calls.lock().unwrap().0 += 1;
        Ok(())
    }

    fn withdraw(&self, pane: &str) {
        apply(
            &mut self.0.ledger.lock().unwrap(),
            &self.0.actor,
            &Mutation::Withdraw {
                id: self.0.spawn.clone(),
                pane: pane.into(),
            },
            4,
        )
        .unwrap();
        self.0.calls.lock().unwrap().1 += 1;
    }
}

fn capacity_returned(engine: &OwnEngine<'_>) {
    assert!(engine.shared.pending.lock().unwrap().is_empty());
    let turns: Vec<_> = (0..16)
        .map(|_| engine.shared.starts.reserve().unwrap())
        .collect();
    assert_eq!(
        engine.shared.starts.reserve().err().unwrap().code(),
        Some("holder_start_queue_full")
    );
    drop(turns);
}

#[test]
fn cancellation_before_placement_prevents_a_late_spawn_record() {
    let holders = Arc::new(Holders::default());
    let engine = OwnEngine::new(holders.clone());
    let (_, _, parent) = engine
        .create_workspace(WAIT, "/w", "w", true, Env::new())
        .unwrap();
    let placement = Placement::new(&parent);
    let placed = OwnEngine {
        shared: Arc::clone(&engine.shared),
        gates: vec![Gate::placing(Place(placement.clone()))],
        saver: None,
    };
    // Pause at registry admission, immediately before the same effect phase
    // reserve_start runs. No callback has been invoked yet.
    let ticket = placed
        .admit_start(
            start_request("w1:p2", None, "/w", Env::new(), None),
            true,
            Some(&parent),
        )
        .unwrap();
    engine.close_pane(WAIT, &parent).unwrap();
    let error = placed.reserve_admitted(ticket, None).err().unwrap();
    assert_eq!(error.code(), Some("pane_creation_cancelled"));
    assert_eq!(placement.pane(), None);
    assert_eq!(*placement.calls.lock().unwrap(), (0, 0));
    assert_eq!(holders.reserved.lock().unwrap().len(), 1);
    capacity_returned(&engine);
}

#[test]
fn cancellation_during_placement_waits_for_the_actual_withdrawal() {
    let holders = Arc::new(Holders::default());
    let engine = OwnEngine::new(holders.clone());
    let (_, _, parent) = engine
        .create_workspace(WAIT, "/w", "w", true, Env::new())
        .unwrap();
    let placement = Placement::new(&parent);
    let (entered, entry) = channel();
    let (release, released) = channel();
    *placement.hold.lock().unwrap() = Some((entered, released));
    let placed = engine.gated(Gate::placing(Place(placement.clone())));
    let (cancelled, cancellation) = channel();
    *holders.cancel_notice.lock().unwrap() = Some(cancelled);
    std::thread::scope(|scope| {
        let create = scope.spawn(|| placed.split_beside(WAIT, &parent, None, Env::new()));
        entry.recv_timeout(BOUND).unwrap();
        let close = scope.spawn(|| engine.close_pane(WAIT, &parent));
        let pane = cancellation.recv_timeout(BOUND).unwrap();
        // The node has confirmed cancel while Place still owns its callback.
        // Registry and admission cannot be reclaimed before it returns.
        assert!(engine.shared.pending.lock().unwrap().contains_key(&pane));
        assert_eq!(placement.pane(), None);
        release.send(()).unwrap();
        let result = create.join().unwrap();
        close.join().unwrap().unwrap();
        assert!(result.is_err());
        assert!(!holders.started().iter().any(|start| start.pane == pane));
    });
    assert_eq!(placement.pane(), None);
    assert_eq!(*placement.calls.lock().unwrap(), (1, 1));
    capacity_returned(&engine);
}

#[test]
fn parent_close_after_check_open_cannot_publish_a_cancelled_split() {
    for close_tab in [false, true] {
        let holders = Arc::new(Holders::default());
        let engine = OwnEngine::new(holders.clone());
        let (_, tab, parent) = engine
            .create_workspace(WAIT, "/w", "w", true, Env::new())
            .unwrap();
        let (entered, entry) = channel();
        let (release, released) = channel();
        let publication = Mutex::new(Some((entered, released)));
        let gated = engine.gated(Gate::both(|| {
            if holders.reserved.lock().unwrap().len() > 1 {
                let hold = publication.lock().unwrap().take();
                if let Some((entered, released)) = hold {
                    entered.send(()).unwrap();
                    released.recv_timeout(BOUND).unwrap();
                }
            }
            Ok(())
        }));
        let (ending, ended) = channel();
        let (finish, finished) = channel();
        *holders.terminate_hold.lock().unwrap() = Some((parent.clone(), ending, finished));
        std::thread::scope(|scope| {
            let create = scope.spawn(|| gated.split_beside(WAIT, &parent, None, Env::new()));
            entry.recv_timeout(BOUND).unwrap();
            let close = scope.spawn(|| {
                if close_tab {
                    engine.close_tab(WAIT, &tab)
                } else {
                    engine.close_pane(WAIT, &parent)
                }
            });
            ended.recv_timeout(BOUND).unwrap();
            // The original parent still exists, but cancellation has won.
            release.send(()).unwrap();
            let result = create.join().unwrap();
            finish.send(()).unwrap();
            close.join().unwrap().unwrap();
            assert_eq!(result.unwrap_err().code(), Some("pane_creation_cancelled"));
        });
        assert!(engine.pane_folders(WAIT).unwrap().is_empty());
        assert_eq!(holders.started().len(), 1);
        capacity_returned(&engine);
    }
}

#[test]
fn an_inflight_tab_close_refuses_late_splits_and_tabs() {
    let holders = Arc::new(Holders::default());
    let engine = OwnEngine::new(holders.clone());
    let (workspace, tab, parent) = engine
        .create_workspace(WAIT, "/w", "w", true, Env::new())
        .unwrap();
    let (ending, ended) = channel();
    let (finish, finished) = channel();
    *holders.terminate_hold.lock().unwrap() = Some((parent.clone(), ending, finished));
    std::thread::scope(|scope| {
        let close = scope.spawn(|| engine.close_tab(WAIT, &tab));
        ended.recv_timeout(BOUND).unwrap();
        let split = engine.split_beside(WAIT, &parent, None, Env::new());
        let tab = engine.create_tab(WAIT, &workspace, "/w", "late", true, Env::new());
        finish.send(()).unwrap();
        close.join().unwrap().unwrap();
        assert_eq!(split.unwrap_err().code(), Some("pane_closing"));
        assert_eq!(tab.unwrap_err().code(), Some("workspace_closing"));
    });
    assert_eq!(holders.started().len(), 1);
    assert!(engine.pane_folders(WAIT).unwrap().is_empty());
    capacity_returned(&engine);
}

#[test]
fn publication_before_tab_close_includes_the_new_pane() {
    let holders = Arc::new(Holders::default());
    let engine = OwnEngine::new(holders.clone());
    let (_, tab, parent) = engine
        .create_workspace(WAIT, "/w", "w", true, Env::new())
        .unwrap();
    let (entered, entry) = channel();
    let (release, released) = channel();
    *holders.hold.lock().unwrap() = Some((entered, released));
    let pane = engine
        .split_beside(WAIT, &parent, None, Env::new())
        .unwrap();
    assert_eq!(entry.recv_timeout(BOUND).unwrap(), pane);
    let starting = engine
        .topology()
        .pane(&pane)
        .unwrap()
        .starting
        .clone()
        .unwrap();
    let closed = engine.close_tab(WAIT, &tab);
    release.send(()).unwrap();
    closed.unwrap();
    assert!(starting.wait().is_err());
    assert!(engine.pane_folders(WAIT).unwrap().is_empty());
    assert!(holders.ended.lock().unwrap().contains(&pane));
    assert!(!holders.started().iter().any(|start| start.pane == pane));
    capacity_returned(&engine);
}

fn free_start_slots_are_full(engine: &OwnEngine<'_>) {
    let turns: Vec<_> = (0..16)
        .map(|_| engine.shared.starts.reserve().unwrap())
        .collect();
    assert_eq!(
        engine.shared.starts.reserve().err().unwrap().code(),
        Some("holder_start_queue_full")
    );
    drop(turns);
}

fn wait_pane_started(engine: &OwnEngine<'_>, pane: &str) {
    let starting = engine.topology().pane(pane).unwrap().starting.clone();
    if let Some(starting) = starting {
        starting.wait().expect("pane holder started cleanly");
    }
}

/// with-hide/hide#4197: 8 panes whose holder start fails with an unknown
/// outcome (drawn via `start_after_answer` or restored via
/// `start_pane_replacing`) must release their `starts::Turn` slots as soon as
/// each start worker returns, while keeping per-pane isolation (#3646). The
/// 9th pane, a new tab, and a split all start at once.
#[test]
fn eight_failed_local_starts_leave_no_start_slot_held() {
    // 1) 8 drawn starts (`start_after_answer`) fail with `Unreachable`.
    let holders = Arc::new(Holders::default());
    let engine = OwnEngine::new(Arc::clone(&holders) as Arc<dyn PaneHolders>);
    let (workspace, _, first) = engine
        .create_workspace(WAIT, "/w", "w", true, Env::new())
        .unwrap();

    holders.lose_starts.store(true, Ordering::Release);
    let mut failed_panes = Vec::new();
    for i in 0..starts::STARTS_AT_ONCE {
        let (_, pane) = engine
            .create_tab(
                WAIT,
                &workspace,
                "/w",
                &format!("fail-{i}"),
                false,
                Env::new(),
            )
            .unwrap();
        failed_panes.push(pane);
    }
    for pane in &failed_panes {
        let starting = engine
            .topology()
            .pane(pane)
            .unwrap()
            .starting
            .clone()
            .unwrap();
        assert!(starting.wait().unwrap_err().reply_unknown());
    }
    holders.lose_starts.store(false, Ordering::Release);

    // Per-pane isolation (#3646) stays: all 8 unresolved intents stay in
    // `pending` and block a duplicate start of their own pane id.
    assert_eq!(
        engine.shared.pending.lock().unwrap().len(),
        starts::STARTS_AT_ONCE
    );
    assert!(
        engine
            .admit_start(
                start_request(&failed_panes[0], None, "/w", Env::new(), None),
                false,
                None,
            )
            .is_err()
    );

    // Zero start slots are held: the 9th pane, a new tab, and a split start at once.
    let (_, ninth) = engine
        .create_tab(WAIT, &workspace, "/w", "ninth", true, Env::new())
        .expect("9th pane starts at once after 8 failures");
    wait_pane_started(&engine, &ninth);
    let split = engine
        .split_beside(WAIT, &first, None, Env::new())
        .expect("split starts at once after 8 failures");
    wait_pane_started(&engine, &split);

    assert!(holders.started().iter().any(|s| s.pane == ninth));
    assert!(holders.started().iter().any(|s| s.pane == split));
    assert_eq!(
        engine.shared.pending.lock().unwrap().len(),
        starts::STARTS_AT_ONCE
    );
    free_start_slots_are_full(&engine);

    // 2) 8 restored panes (`start_pane_replacing`, already in topology with
    //    `accepted = true`) fail with `Unreachable`: the 9th pane and a new
    //    tab still start at once.
    let restore_holders = Arc::new(Holders::default());
    let restore_engine = OwnEngine::new(Arc::clone(&restore_holders) as Arc<dyn PaneHolders>);
    let (ws, _, seed) = restore_engine
        .create_workspace(WAIT, "/w", "w", true, Env::new())
        .unwrap();
    let mut panes = vec![seed];
    for i in 1..=starts::STARTS_AT_ONCE {
        let (_, pane) = restore_engine
            .create_tab(WAIT, &ws, "/w", &format!("r-{i}"), false, Env::new())
            .unwrap();
        wait_pane_started(&restore_engine, &pane);
        panes.push(pane);
    }
    restore_holders.lose_starts.store(true, Ordering::Release);
    for pane in &panes[..starts::STARTS_AT_ONCE] {
        let err = restore_engine
            .start_pane_replacing(pane, None, "/w", Env::new(), None, None)
            .unwrap_err();
        assert!(err.reply_unknown(), "{err:?}");
    }
    restore_holders.lose_starts.store(false, Ordering::Release);
    assert_eq!(
        restore_engine.shared.pending.lock().unwrap().len(),
        starts::STARTS_AT_ONCE
    );
    restore_engine
        .start_pane_replacing(
            &panes[starts::STARTS_AT_ONCE],
            None,
            "/w",
            Env::new(),
            None,
            None,
        )
        .expect("9th restored pane starts at once after 8 failures");
    let (_, extra) = restore_engine
        .create_tab(WAIT, &ws, "/w", "after-restore", true, Env::new())
        .expect("new tab starts at once after 8 restore failures");
    wait_pane_started(&restore_engine, &extra);
    assert_eq!(
        restore_engine.shared.pending.lock().unwrap().len(),
        starts::STARTS_AT_ONCE
    );
    free_start_slots_are_full(&restore_engine);
}

/// Fake device `NodeLink` whose next `fail_starts` `PaneCall::StartReserved`
/// RPCs time out (`LinkError::Unknown` -> `HolderError::Unreachable` ->
/// `EngineError::Unanswered`), and whose later starts succeed.
struct TimeoutDeviceLink {
    fail_starts: std::sync::atomic::AtomicUsize,
    incarnation: std::sync::atomic::AtomicU64,
    started: Mutex<Vec<String>>,
}

impl hide_node_link::link::NodeLink for TimeoutDeviceLink {
    fn call(
        &self,
        call: hide_node_link::protocol::Call,
        _: Duration,
    ) -> Result<hide_node_link::link::LinkAnswer, hide_node_link::link::LinkError> {
        use hide_node_link::holders::PaneCall;
        use hide_node_link::link::LinkError;
        use hide_node_link::protocol::Call;
        let Call::Pane { call } = call else {
            return Err(LinkError::Unknown(format!("unexpected call {call:?}")));
        };
        let ok = |value: serde_json::Value| Ok(serde_json::json!({ "Ok": value }).into());
        match call {
            PaneCall::Recovered { .. } => ok(serde_json::json!({
                "owner": 1,
                "last_request": 0,
                "closed": [],
                "ended": [],
                "present": [],
                "recoverable": [],
            })),
            PaneCall::Reserve { .. } => {
                let inc = self.incarnation.fetch_add(1, Ordering::AcqRel) + 1;
                ok(serde_json::json!({ "incarnation": inc }))
            }
            PaneCall::StartReserved { start, .. } => {
                // One failure for each start that asks while any is left, also
                // when several ask at once.
                if self
                    .fail_starts
                    .fetch_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                        left.checked_sub(1)
                    })
                    .is_ok()
                {
                    return Err(LinkError::Unknown(
                        "the device did not answer before the start deadline".to_owned(),
                    ));
                }
                self.started.lock().unwrap().push(start.pane);
                ok(serde_json::Value::Null)
            }
            PaneCall::Cancel { .. } | PaneCall::Retire { .. } | PaneCall::Terminate { .. } => {
                ok(serde_json::Value::Null)
            }
            PaneCall::ShellLaunch => ok(serde_json::Value::Null),
            other => Err(LinkError::Unknown(format!(
                "unexpected pane call {other:?}"
            ))),
        }
    }
}

/// with-hide/hide#4197: 8 device panes whose `LinkPanes::start_reserved` RPCs
/// time out (`LinkError::Unknown` -> `HolderError::Unreachable`) leave zero
/// start slots held: the 9th pane, a new tab, and a split start at once.
#[test]
fn eight_device_link_start_timeouts_leave_no_start_slot_held() {
    use hide_node_link::link_panes::LinkPanes;

    let link = Arc::new(TimeoutDeviceLink {
        fail_starts: std::sync::atomic::AtomicUsize::new(0),
        incarnation: std::sync::atomic::AtomicU64::new(0),
        started: Mutex::new(Vec::new()),
    });
    let holders: Arc<dyn PaneHolders> = Arc::new(LinkPanes::new(
        Arc::clone(&link) as Arc<dyn hide_node_link::link::NodeLink>,
        Arc::new(drop),
    ));
    holders.recovered(BOUND).unwrap();
    let engine = OwnEngine::new(Arc::clone(&holders));
    let (workspace, _, first) = engine
        .create_workspace(WAIT, "/remote", "remote", true, Env::new())
        .unwrap();

    // The first pane's own start takes none of the failures below.
    wait_pane_started(&engine, &first);

    // Next 8 device starts time out on `LinkPanes::start_reserved` RPC.
    link.fail_starts
        .store(starts::STARTS_AT_ONCE, Ordering::Release);
    let mut failed = Vec::new();
    for i in 0..starts::STARTS_AT_ONCE {
        let (_, pane) = engine
            .create_tab(
                WAIT,
                &workspace,
                "/remote",
                &format!("timeout-{i}"),
                false,
                Env::new(),
            )
            .unwrap();
        failed.push(pane);
    }
    for pane in &failed {
        let starting = engine
            .topology()
            .pane(pane)
            .unwrap()
            .starting
            .clone()
            .unwrap();
        assert!(starting.wait().unwrap_err().reply_unknown());
    }
    assert_eq!(
        engine.shared.pending.lock().unwrap().len(),
        starts::STARTS_AT_ONCE
    );

    // 9th pane (new tab) and a split start at once over the same `LinkPanes`,
    // while the 8 unresolved device panes remain isolated in `pending`.
    let (_, ninth) = engine
        .create_tab(WAIT, &workspace, "/remote", "ninth-tab", true, Env::new())
        .expect("9th device pane starts at once after 8 RPC timeouts");
    wait_pane_started(&engine, &ninth);
    let split = engine
        .split_beside(WAIT, &first, None, Env::new())
        .expect("device split starts at once after 8 RPC timeouts");
    wait_pane_started(&engine, &split);

    let started = link.started.lock().unwrap().clone();
    assert!(started.contains(&ninth), "{started:?}");
    assert!(started.contains(&split), "{started:?}");
    assert_eq!(
        engine.shared.pending.lock().unwrap().len(),
        starts::STARTS_AT_ONCE
    );
    free_start_slots_are_full(&engine);
}

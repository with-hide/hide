//! PRD mission-worker-sleep through the runtime: a letter to an agent Hide
//! put to sleep, the wake a `request`, `block` or reply asks for, a finished
//! mission's agents put to sleep, and `hide agent sleep`. The engine workers
//! are not run (the live context's runtime is gone, so nothing they do comes
//! back); what they hand back is fed in through the calls a worker makes.

use super::*;
use crate::agent_sleep::{SleepPhase, SleepRecord, WakeMode};
use crate::agent_sleep_engine::{EndError, Opened, WakeOutcome};
use crate::coordination::AgentRecord;
use crate::delivery::Actor;
use crate::delivery::ledger::{Ledger, Letter, State};
use crate::memory_pressure::PressureReading;
use crate::workspace_control::Query;
use hide_node_link::memory::{MemoryPressure, PressureAnswer, PressureSource};

const CHECKOUT: &str = "/private/tmp/hide-mission-worker-sleep";
const TABS: [&str; 2] = ["w-order:t1", "w-order:t2"];
pub(super) const LEAD: &str = "w-order:t1:p";
pub(super) const WORKER: &str = "w-order:t2:p";

/// The agent's conversation id in `pane`, in the shape Claude Code's are.
pub(super) fn native(pane: &str) -> String {
    let digest = crate::engine::tokens::session_digest(pane).unwrap();
    format!(
        "{}-{}-{}-{}-{}",
        &digest[..8],
        &digest[8..12],
        &digest[12..16],
        &digest[16..20],
        &digest[20..32]
    )
}

pub(super) fn actor(pane: &str) -> Actor {
    Actor {
        pane_id: pane.into(),
        name: format!("{pane}-agent"),
        kind: "claude".into(),
        device_id: crate::node::TEST_NODE.into(),
        session: crate::engine::tokens::session_digest(&native(pane)),
    }
}

pub(super) fn registration(id: &str, pane: &str, parent: Option<&str>) -> AgentRecord {
    AgentRecord {
        id: id.into(),
        name: Some(format!("{pane}-agent")),
        machine: crate::node::TEST_NODE.into(),
        host_scope: "scope".into(),
        native_machine: "fixture-machine".into(),
        session: native(pane),
        instance: format!("terminal-{pane}"),
        pane: pane.into(),
        parent: parent.map(str::to_owned),
        origin: None,
        project: None,
        actor: actor(pane),
        ended: false,
        ended_explicitly: false,
        terminal_id: None,
        forked: false,
        successor: None,
        end: None,
        said_at: None,
        child_turn: None,
    }
}

fn record(pane: &str) -> SleepRecord {
    serde_json::from_value(serde_json::json!({
        "phase": "sleeping", "kind": "claude", "session_id": native(pane),
        "identity_label": pane, "last_activity": "0", "workspace_label": "Fixture",
        "since_unix_ms": 1_000, "cwd": CHECKOUT,
    }))
    .unwrap()
}

/// The two-tab session with `front` in front: the lead at work in t1, and,
/// when `worker` gives its status, the worker in t2.
pub(super) fn session(front: &str, worker: Option<&str>) -> SessionSnapshotPayload {
    session_with(&TABS, front, "working", worker)
}

/// [`session`] over the tabs `tabs`, with the lead's status `lead`.
pub(super) fn session_with(
    tabs: &[&str],
    front: &str,
    lead: &str,
    worker: Option<&str>,
) -> SessionSnapshotPayload {
    let mut payload = tab_order_payload(CHECKOUT, tabs, tabs, front);
    let mut agents = vec![serde_json::json!({
        "id": "lead", "pane_id": LEAD, "agent": "claude", "agent_status": lead,
        "state_change_seq": 1, "cwd": CHECKOUT,
        "agent_session": {"kind": "id", "value": native(LEAD)},
        "lineage_session": crate::engine::tokens::session_digest(&native(LEAD)),
    })];
    if let Some(status) = worker {
        agents.push(serde_json::json!({
            "id": "worker", "pane_id": WORKER, "agent": "claude", "agent_status": status,
            "state_change_seq": 4, "cwd": CHECKOUT,
            "agent_session": {"kind": "id", "value": native(WORKER)},
            "lineage_session": crate::engine::tokens::session_digest(&native(WORKER)),
            "tokens": {"task": "Fix the parser"}
        }));
    }
    let owned: SessionSnapshotPayload =
        crate::sidebar::owned_label_fixture(serde_json::json!({ "agents": agents })).unwrap();
    payload.agents.extend(owned.agents);
    payload
}

/// A live runtime showing `session`, with the engine's agents observed for
/// delivery and registrations `agent-1` (the lead) and `agent-2` (the
/// worker, the lead's child).
pub(super) fn live(session: SessionSnapshotPayload) -> Runtime {
    let (mut runtime, _) = live_tab_order_runtime(CHECKOUT);
    runtime.snapshot.ui_state.agent_sleep_after_hours = Some(24);
    show(&mut runtime, session);
    let mut ledger = Ledger::default();
    ledger.agents.push(registration("agent-1", LEAD, None));
    ledger
        .agents
        .push(registration("agent-2", WORKER, Some("agent-1")));
    ledger.next_id = 3;
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    runtime
}

/// Gives `runtime` the Workspace views a pane's command is checked against;
/// the folder lives as long as the returned guard.
fn views(runtime: Runtime) -> (Runtime, tempfile::TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let runtime =
        super::workspace_view::with_views_only(runtime, &folder.path().join("views.json"));
    (runtime, folder)
}

/// The operator brings `tab` on screen.
fn visit(runtime: &mut Runtime, tab: &str) {
    let checkout = workspace::checkout_id_for_path("workspace:order", Path::new(CHECKOUT));
    runtime.dispatch_json(&focus_tab_event(&checkout, tab));
}

pub(super) fn show(runtime: &mut Runtime, session: SessionSnapshotPayload) {
    runtime.ingest_session(Ok(session.clone()));
    runtime.observe_delivery_laid(crate::node::TEST_NODE, &session, Some("scope"), None);
}

/// Registrations `agent-1` (the lead) and one per pane of `panes`, each
/// asleep in its pane.
pub(super) fn sleepers(panes: &[&str]) -> Runtime {
    let mut runtime = live(session("w-order:t1", None));
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    ledger.agents.retain(|record| record.id == "agent-1");
    for (index, pane) in panes.iter().enumerate() {
        ledger.agents.push(registration(
            &format!("agent-{}", index + 2),
            pane,
            Some("agent-1"),
        ));
        runtime
            .snapshot
            .ui_state
            .agent_sleep
            .records
            .insert((*pane).into(), record(pane));
    }
    ledger.next_id = panes.len() as u64 + 2;
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    runtime
}

/// The lead's letter of `kind` to the agent in `to`, as the store keeps it.
pub(super) fn letter(runtime: &mut Runtime, to: &str, kind: &str) -> String {
    letter_from(runtime, LEAD, to, kind)
}

/// The letter of `kind` from the agent in `from` to the agent in `to`,
/// published as the store publishes each save.
pub(super) fn letter_from(runtime: &mut Runtime, from: &str, to: &str, kind: &str) -> String {
    letters_from(runtime, &[(from, to, kind)]).remove(0)
}

/// Each `(from, to, kind)` letter in turn, all published in one save of the
/// store, as sends that land together are.
pub(super) fn letters_from(runtime: &mut Runtime, letters: &[(&str, &str, &str)]) -> Vec<String> {
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    let ids = letters
        .iter()
        .map(|(from, to, kind)| {
            let intent = format!("{to}-{kind}-{}", ledger.next_id);
            crate::delivery::mailbox::send(
                &mut ledger,
                &actor(from),
                &actor(to),
                &intent,
                "Fix the next bug",
                kind,
                None,
                unix_milliseconds(),
            )
            .unwrap()
            .id
        })
        .collect();
    runtime.publish_delivery(Arc::new(ledger), true);
    ids
}

/// The reply `from` writes to letter `id` with `hide letter reply`, as the
/// store keeps it.
pub(super) fn reply(runtime: &mut Runtime, from: &str, id: &str) -> String {
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    let reply = crate::delivery::mailbox::apply(
        &mut ledger,
        &actor(from),
        None,
        &crate::delivery::Command::Reply {
            id: id.into(),
            intent: format!("reply-{id}"),
            body: "Noted".into(),
            now: false,
        },
        unix_milliseconds(),
    )
    .unwrap();
    runtime.publish_delivery(Arc::new(ledger), true);
    reply["id"].as_str().unwrap().to_owned()
}

pub(super) fn phase(runtime: &Runtime, pane: &str) -> Option<SleepPhase> {
    runtime
        .snapshot
        .ui_state
        .agent_sleep
        .records
        .get(pane)
        .map(|record| record.phase)
}

/// Changes the letter `id` by `edit` and publishes the ledger as the store
/// does.
pub(super) fn edit_letter(runtime: &mut Runtime, id: &str, edit: impl FnOnce(&mut Letter)) {
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    edit(
        ledger
            .letters
            .iter_mut()
            .find(|letter| letter.id == id)
            .unwrap(),
    );
    runtime.publish_delivery(Arc::new(ledger), true);
}

/// B1: a letter to a registered agent asleep in its pane is taken by the
/// store, pending, by its registration id and by the pane it sleeps in,
/// where it was refused `target_unavailable` before.
#[test]
fn a_letter_to_a_sleeping_agent_is_taken_and_waits() {
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _views) = views(sleepers(&[WORKER]));
    show(&mut runtime, session("w-order:t1", None));
    assert!(!runtime.delivery_observations.contains_key(WORKER));
    let context = runtime
        .workspace_control_query(crate::node::TEST_NODE, LEAD, Query::Info)
        .unwrap()
        .context;
    let runtime = Arc::new(Mutex::new(runtime));
    let (_worker, client) = crate::delivery::worker::Worker::store(
        Arc::downgrade(&runtime),
        crate::handle::ChangeNotifier::noop(),
        root.path().join("delivery.sqlite3"),
    )
    .unwrap();
    runtime.lock().unwrap().install_delivery_client(client);
    for (target, intent) in [("agent-2", "by-id"), (WORKER, "by-pane")] {
        let prepared = runtime
            .lock()
            .unwrap()
            .prepare_delivery(
                crate::node::TEST_NODE,
                LEAD,
                &context,
                None,
                crate::delivery::Command::Send {
                    target: target.into(),
                    intent: intent.into(),
                    body: "Fix the next bug".into(),
                    kind: "report".into(),
                    now: false,
                    force: false,
                },
            )
            .unwrap();
        let sent = prepared.run(std::time::Duration::from_secs(10)).unwrap();
        assert_eq!(sent["state"], "pending");
        assert_eq!(sent["recipient"]["pane_id"], WORKER);
    }
    // A report wakes no one (B3).
    let mut guard = runtime.lock().unwrap();
    guard.drive_letter_wakes();
    assert_eq!(phase(&guard, WORKER), Some(SleepPhase::Sleeping));
}

/// B2, B3: a `report` or `progress` letter leaves its recipient asleep; a
/// `request` wakes it with its conversation resumed, and more letters to it
/// while it wakes start no second wake.
#[test]
fn a_request_wakes_a_sleeping_agent_and_a_report_waits() {
    let mut runtime = sleepers(&[WORKER]);
    letter(&mut runtime, WORKER, "report");
    letter(&mut runtime, WORKER, "progress");
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Sleeping));
    letter(&mut runtime, WORKER, "request");
    assert!(runtime.drive_letter_wakes());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
    letter(&mut runtime, WORKER, "block");
    assert!(!runtime.drive_letter_wakes());
    assert_eq!(runtime.letter_wakes_running(), 1);
}

/// A request nobody takes in wakes its recipient once: after the agent
/// sleeps again it waits as a letter to an awake agent does, so a sleep and
/// a wake cannot follow each other for the same letter, while a new request
/// still wakes it. A request a prompt hook took before the sleep wakes no one.
#[test]
fn a_request_wakes_its_recipient_once_and_a_taken_one_not_at_all() {
    let mut runtime = sleepers(&[WORKER]);
    let taken = letter(&mut runtime, WORKER, "request");
    edit_letter(&mut runtime, &taken, |letter| {
        letter.bell_sent = true;
        letter.state = State::Delivered;
        letter.hook_confirmed = Some(true);
    });
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Sleeping));
    letter(&mut runtime, WORKER, "request");
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
    // It wakes, nobody reads the letter, and the agent sleeps again.
    let sleep = &mut runtime.snapshot.ui_state.agent_sleep.records;
    sleep.remove(WORKER);
    runtime.letter_wakes.touch();
    runtime.drive_letter_wakes();
    runtime
        .snapshot
        .ui_state
        .agent_sleep
        .records
        .insert(WORKER.into(), record(WORKER));
    runtime.letter_wakes.touch();
    runtime.drive_letter_wakes();
    assert_eq!(
        phase(&runtime, WORKER),
        Some(SleepPhase::Sleeping),
        "the same letter does not wake it again"
    );
    letter(&mut runtime, WORKER, "block");
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
}

/// B4: letters to five sleeping agents wake four at once, in the order the
/// letters came; the fifth wakes when one of the four is awake.
#[test]
fn letter_wakes_run_four_at_a_time_in_the_order_the_letters_came() {
    let panes = ["w9:p1", "w9:p2", "w9:p3", "w9:p4", "w9:p5"];
    let mut runtime = sleepers(&panes);
    for pane in panes {
        letter(&mut runtime, pane, "request");
    }
    runtime.drive_letter_wakes();
    let waking = |runtime: &Runtime| {
        panes
            .iter()
            .filter(|pane| phase(runtime, pane) == Some(SleepPhase::Waking))
            .copied()
            .collect::<Vec<_>>()
    };
    assert_eq!(waking(&runtime), panes[..4]);
    // The first is awake: its record goes.
    runtime
        .snapshot
        .ui_state
        .agent_sleep
        .records
        .remove(panes[0]);
    runtime.letter_wakes.touch();
    runtime.drive_letter_wakes();
    assert_eq!(waking(&runtime), panes[1..]);
}

/// B6: a wake that fails leaves the `request` and `block` letters waiting on
/// it pending, with the wake's reason for their senders, as it leaves a
/// `report` (PRD letters-missions-simplify B6); the next `request` tries the
/// wake again.
#[test]
fn a_failed_letter_wake_leaves_its_requests_pending_and_the_next_one_tries_again() {
    let mut runtime = sleepers(&[WORKER]);
    let report = letter(&mut runtime, WORKER, "report");
    let request = letter(&mut runtime, WORKER, "request");
    runtime.drive_letter_wakes();
    runtime.ingest_agent_wake(
        WORKER,
        WakeMode::Resume,
        WakeOutcome::Failed {
            reason: crate::agent_sleep_engine::WAKE_FOLDER_MISSING.into(),
            detail: "fixture".into(),
            passing: false,
        },
    );
    runtime.drive_letter_wakes();
    let failed = runtime.letter_wake_failures();
    assert_eq!(
        failed.get(&request).map(String::as_str),
        Some(crate::agent_sleep_engine::WAKE_FOLDER_MISSING)
    );
    assert!(!failed.contains_key(&report));
    let ledger = runtime.delivery_state().unwrap();
    let waiting = ledger
        .letters
        .iter()
        .find(|letter| letter.id == request)
        .unwrap();
    assert_eq!(waiting.state, State::Pending);
    assert!(waiting.waiting_answer);
    runtime.publish_delivery(ledger, true);
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Failed));
    letter(&mut runtime, WORKER, "request");
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
}

/// The wake's answer that it typed nothing for a cause that can pass: the
/// node of an off-screen device pane could not hold the resume line
/// (with-hide/hide-private#660).
fn refused_wake() -> WakeOutcome {
    WakeOutcome::Failed {
        reason: crate::agent_sleep_engine::WAKE_NOT_RESUMED.into(),
        detail: "pane_input_cancelled: Pane input delivery exceeded its deadline".into(),
        passing: true,
    }
}

/// with-hide/hide-private#660, #675: a letter wake the engine refused before
/// typing anything is not given up at once; the same wake is asked again
/// once its wait has passed, and the sender is told the wake's reason only
/// when the third wake in a row is refused as well.
#[test]
fn a_letter_wake_refused_before_typing_is_tried_again_and_given_up_on_the_third() {
    let mut runtime = sleepers(&[WORKER]);
    let request = letter(&mut runtime, WORKER, "request");
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
    for wake in 1..=2 {
        runtime.ingest_agent_wake(WORKER, WakeMode::Resume, refused_wake());
        runtime.drive_letter_wakes();
        assert!(
            runtime.letter_wake_failures().is_empty(),
            "wake {wake} was refused and its letter still waits"
        );
        // Nothing starts again before the wait has passed.
        runtime.letter_wakes.touch();
        runtime.drive_letter_wakes();
        assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Failed));
        runtime.letter_wake_retries_due();
        runtime.drive_letter_wakes();
        assert_eq!(
            phase(&runtime, WORKER),
            Some(SleepPhase::Waking),
            "wake {} starts",
            wake + 1
        );
    }
    runtime.ingest_agent_wake(WORKER, WakeMode::Resume, refused_wake());
    runtime.drive_letter_wakes();
    assert_eq!(
        runtime
            .letter_wake_failures()
            .get(&request)
            .map(String::as_str),
        Some(crate::agent_sleep_engine::WAKE_NOT_RESUMED)
    );
    runtime.letter_wake_retries_due();
    runtime.letter_wakes.touch();
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Failed));
}

/// A refused letter wake whose next try brings the agent back leaves its
/// letter pending for the bell, and the next refusal of a later sleep
/// starts the count again.
#[test]
fn a_letter_wake_that_comes_back_on_its_next_try_keeps_its_letter() {
    let mut runtime = sleepers(&[WORKER]);
    let request = letter(&mut runtime, WORKER, "request");
    runtime.drive_letter_wakes();
    runtime.ingest_agent_wake(WORKER, WakeMode::Resume, refused_wake());
    runtime.drive_letter_wakes();
    runtime.letter_wake_retries_due();
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
    // The agent is back: its record goes.
    runtime.snapshot.ui_state.agent_sleep.records.remove(WORKER);
    runtime.letter_wakes.touch();
    runtime.drive_letter_wakes();
    assert!(runtime.letter_wake_failures().is_empty());
    let ledger = runtime.delivery_state().unwrap();
    let kept = ledger
        .letters
        .iter()
        .find(|letter| letter.id == request)
        .unwrap();
    assert_eq!(kept.state, State::Pending);
}

/// A wake that may have typed its start, or failed for a cause that stays,
/// is not asked again: its sender is told at once.
#[test]
fn a_letter_wake_that_may_have_typed_is_given_up_at_once() {
    let mut runtime = sleepers(&[WORKER]);
    let request = letter(&mut runtime, WORKER, "request");
    runtime.drive_letter_wakes();
    runtime.ingest_agent_wake(
        WORKER,
        WakeMode::Resume,
        WakeOutcome::Failed {
            reason: crate::agent_sleep_engine::WAKE_NOT_READY.into(),
            detail: "the engine's answer never came".into(),
            passing: false,
        },
    );
    runtime.drive_letter_wakes();
    assert_eq!(
        runtime
            .letter_wake_failures()
            .get(&request)
            .map(String::as_str),
        Some(crate::agent_sleep_engine::WAKE_NOT_READY)
    );
}

/// D-16: a `request` to an agent whose wake failed that finds no
/// connection to wake it on waits, rather than failing with the earlier
/// wake's reason.
#[test]
fn a_failed_sleeper_waits_for_a_connection() {
    let mut runtime = sleepers(&[WORKER]);
    runtime
        .snapshot
        .ui_state
        .agent_sleep
        .records
        .get_mut(WORKER)
        .unwrap()
        .phase = SleepPhase::Failed;
    runtime.live = None;
    let request = letter(&mut runtime, WORKER, "request");
    runtime.drive_letter_wakes();
    assert!(!runtime.letter_wake_failures().contains_key(&request));
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Failed));
}

/// B7: a restart reads a wake that was running as asleep again, and the
/// request still pending wakes it again.
#[test]
fn a_restart_queues_the_wake_a_pending_request_still_needs() {
    let mut runtime = sleepers(&[WORKER]);
    letter(&mut runtime, WORKER, "request");
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
    // What a restart reads back.
    runtime.snapshot.ui_state.agent_sleep.after_load();
    runtime.letter_wakes = Default::default();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Sleeping));
    let ledger = runtime.delivery_state().unwrap();
    runtime.publish_delivery(ledger, false);
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
}

/// The machine's memory pressure at `level`, read at `now`.
fn pressure(runtime: &mut Runtime, level: MemoryPressure, now: u64) {
    runtime.ingest_memory_pressure(
        None,
        PressureReading {
            answer: Ok(PressureAnswer::level(level, PressureSource::System)),
            read_at_unix_ms: now,
        },
    );
}

pub(super) const MINUTE: u64 = 60 * 1000;

/// A worker asleep in its pane that a `request` woke, back with the
/// conversation it resumed, whose last reply came 51 minutes before the wake
/// (with-hide/hide#2627): the runtime, the letter's id and when it came back.
fn woken_worker() -> (Runtime, String, u64) {
    let mut runtime = sleepers(&[WORKER]);
    let id = letter(&mut runtime, WORKER, "request");
    assert!(runtime.drive_letter_wakes());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
    runtime.ingest_agent_wake(WORKER, WakeMode::Resume, WakeOutcome::Started);
    let mut back = session("w-order:t1", Some("idle"));
    let worker = back
        .agents
        .iter_mut()
        .find(|agent| agent.pane_id.as_deref() == Some(WORKER))
        .unwrap();
    worker.facts = Some(crate::request_view::RowFacts {
        native_session_id: Some(native(WORKER)),
        last_reply_at_unix_ms: Some(unix_milliseconds() - 51 * MINUTE),
        ..Default::default()
    });
    show(&mut runtime, back);
    let woke = unix_milliseconds();
    assert_eq!(phase(&runtime, WORKER), None, "the worker is back");
    (runtime, id, woke)
}

/// The minute decision at `at` under memory pressure, and the worker's sleep
/// phase after it.
fn pressure_minute(runtime: &mut Runtime, at: u64) -> Option<SleepPhase> {
    pressure(runtime, MemoryPressure::Warning, at);
    runtime.tick_agent_sleep(at);
    phase(runtime, WORKER)
}

/// with-hide/hide#2627: a worker a `request` woke stays awake under memory
/// pressure until the letter reaches it, though the conversation it resumed
/// ended long before its sleep. In order: the wake, a pressure minute, a
/// later one while the doorbell still holds the letter, then the doorbell.
/// Once its prompt hook takes the bell, the next pressure minute takes the
/// worker, and the letter it took wakes it no more.
#[test]
fn a_worker_a_letter_woke_is_not_slept_by_pressure_before_the_letter_reaches_it() {
    let (mut runtime, id, woke) = woken_worker();

    // The pressure minute, ten seconds after the wake: its idle time starts
    // at the wake, and a letter waits for it. Either keeps it awake here;
    // the next minute checks the letter alone, and the clock alone is
    // `agent_sleep`'s tests' (`the_idle_clock_of_an_agent_that_came_back_starts_at_its_wake`,
    // `a_wake_counts_as_a_look_so_its_old_conversation_does_not_sleep_it_again`).
    assert_eq!(
        pressure_minute(&mut runtime, woke + 10_000),
        None,
        "ten seconds on"
    );
    // Half an hour on, its session read has not settled the resumed turn,
    // so the doorbell still holds the letter; the letter alone keeps it awake.
    let held = woke + 31 * MINUTE;
    let ledger = runtime.delivery_state().unwrap();
    let waiting = ledger
        .letters
        .iter()
        .find(|letter| letter.id == id)
        .unwrap();
    let patience = crate::delivery::doorbell::Patience::of(waiting);
    assert_eq!(
        runtime
            .delivery_bell_verdict(&actor(WORKER), patience, held)
            .err(),
        Some(crate::delivery::doorbell::Hold::SessionUnread)
    );
    assert_eq!(
        pressure_minute(&mut runtime, held),
        None,
        "a letter waits for it"
    );

    // The doorbell: the read settles the turn, and the pane takes the bell.
    runtime
        .delivery_observations
        .get_mut(WORKER)
        .unwrap()
        .reads(hide_session::turns::Waiting::Nothing);
    assert_eq!(
        runtime
            .delivery_bell_verdict(&actor(WORKER), patience, held + MINUTE / 2)
            .err(),
        None,
        "the worker's pane takes the letter's bell"
    );

    // The bell is typed and its prompt hook takes and confirms the letter:
    // nothing holds the worker but its idle time.
    edit_letter(&mut runtime, &id, |letter| {
        letter.bell_sent = true;
        letter.bell_typed_at_unix_ms = Some(held + MINUTE / 2);
        letter.state = State::Delivered;
        letter.hook_confirmed = Some(true);
    });
    assert_eq!(
        pressure_minute(&mut runtime, held + MINUTE),
        Some(SleepPhase::Ending),
        "the next pressure minute takes it"
    );
    assert!(runtime.ingest_agent_sleep_end(WORKER, Ok(9)));
    runtime.drive_letter_wakes();
    assert_eq!(
        phase(&runtime, WORKER),
        Some(SleepPhase::Sleeping),
        "the letter it took wakes it no more"
    );
}

/// A bell typed into the pane can go to a screen of the agent's own and
/// never reach its conversation: once a later sleep takes the worker, a
/// letter whose bell was typed but not taken wakes it, as one never rung
/// does, so the doorbell rings it again.
#[test]
fn a_letter_whose_bell_was_typed_but_not_taken_wakes_its_recipient_after_a_later_sleep() {
    let (mut runtime, woke_for, woke) = woken_worker();
    edit_letter(&mut runtime, &woke_for, |letter| {
        letter.state = State::Delivered;
        letter.hook_confirmed = Some(true);
    });
    // A request while it is awake: its bell is typed and pulled, but the hook
    // timed out before confirming (only `handed_at_unix_ms` was recorded).
    let id = letter(&mut runtime, WORKER, "request");
    edit_letter(&mut runtime, &id, |letter| {
        letter.bell_sent = true;
        letter.bell_typed_at_unix_ms = Some(woke + MINUTE);
        letter.handed_at_unix_ms = Some(woke + MINUTE + 500);
    });
    assert_eq!(
        pressure_minute(&mut runtime, woke + 31 * MINUTE),
        Some(SleepPhase::Ending),
        "the bell ended the hold, and pressure takes it"
    );
    assert!(runtime.ingest_agent_sleep_end(WORKER, Ok(9)));
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Sleeping));
    runtime.drive_letter_wakes();
    assert_eq!(
        phase(&runtime, WORKER),
        Some(SleepPhase::Waking),
        "the letter its pane did not take wakes it"
    );
}

/// The letters that hold their recipient awake: a pending one whose bell
/// was not typed and that no prompt hook was handed, and none that rang, was
/// handed over, taken in, cancelled, superseded, ended with no recipient or
/// expired.
#[test]
fn only_a_pending_letter_yet_to_reach_the_conversation_holds_its_recipient() {
    let mut runtime = live(session("w-order:t1", Some("idle")));
    let id = letter(&mut runtime, WORKER, "request");
    let worker = runtime
        .snapshot
        .navigator
        .agents
        .iter()
        .find(|agent| agent.pane_id == WORKER)
        .cloned()
        .unwrap();
    for (state, rung, holds) in [
        (State::Pending, false, true),
        (State::Pending, true, false),
        (State::Delivered, false, false),
        (State::Acknowledged, false, false),
        (State::Cancelled, false, false),
        (State::Superseded, false, false),
        (State::NoRecipient, false, false),
        (State::Expired, false, false),
    ] {
        edit_letter(&mut runtime, &id, |letter| {
            letter.state = state;
            letter.bell_sent = rung;
        });
        let waits = crate::agent_sleep::PaneSessions::letters(
            &runtime.delivery_state().unwrap(),
            |actor| runtime.turn_asks(actor),
        );
        assert_eq!(waits.holds(&worker), holds, "{state:?}, rung {rung}");
    }
    // No bell is coming for a progress letter its recipient waits on no
    // answer of (`Ledger::rings`): it holds no one awake, and asleep it
    // waits for the next wake.
    edit_letter(&mut runtime, &id, |letter| {
        letter.state = State::Pending;
        letter.bell_sent = false;
        letter.handed = false;
        letter.kind = "progress".into();
    });
    let waits =
        crate::agent_sleep::PaneSessions::letters(&runtime.delivery_state().unwrap(), |actor| {
            runtime.turn_asks(actor)
        });
    assert!(!waits.holds(&worker));
}

/// A bell at rest names every letter waiting for its recipient (` · and 1
/// more`), and the doorbell rings only the oldest: a letter queued before
/// another letter's bell was typed into the pane holds its recipient no
/// more, while one queued after that bell still does.
#[test]
fn a_bell_for_an_older_letter_ends_the_hold_of_the_letters_it_names() {
    let mut runtime = live(session("w-order:t1", Some("idle")));
    let [report, request] = <[String; 2]>::try_from(letters_from(
        &mut runtime,
        &[(LEAD, WORKER, "report"), (LEAD, WORKER, "request")],
    ))
    .unwrap();
    let worker = runtime
        .snapshot
        .navigator
        .agents
        .iter()
        .find(|agent| agent.pane_id == WORKER)
        .cloned()
        .unwrap();
    let queued = runtime
        .delivery_state()
        .unwrap()
        .letters
        .iter()
        .find(|letter| letter.id == request)
        .unwrap()
        .created_at_unix_ms;
    let holds = |runtime: &Runtime| {
        crate::agent_sleep::PaneSessions::letters(&runtime.delivery_state().unwrap(), |actor| {
            runtime.turn_asks(actor)
        })
        .holds(&worker)
    };
    assert!(holds(&runtime), "both letters wait");
    // A bell for another session in the pane, or for another pane, names
    // nothing waiting for this one.
    edit_letter(&mut runtime, &report, |letter| {
        letter.bell_sent = true;
        letter.bell_typed_at_unix_ms = Some(queued);
        letter.recipient.session = Some("an-earlier-session".into());
    });
    assert!(holds(&runtime), "a bell for another session");
    edit_letter(&mut runtime, &report, |letter| {
        letter.recipient = actor(LEAD);
    });
    assert!(holds(&runtime), "a bell for another pane");
    edit_letter(&mut runtime, &report, |letter| {
        letter.recipient = actor(WORKER);
    });
    assert!(!holds(&runtime), "the report's bell names the request");
    edit_letter(&mut runtime, &report, |letter| {
        letter.bell_typed_at_unix_ms = Some(queued - 1);
    });
    assert!(
        holds(&runtime),
        "a bell typed before the request was queued"
    );
}

fn mission(status: &str) -> crate::missions::Mission {
    serde_json::from_value(serde_json::json!({
        "id": "mission-1", "title": "Fix the bug", "project": CHECKOUT,
        "device_id": crate::node::TEST_NODE,
        "conductor": {"actor": actor(LEAD), "agent_id": "agent-1"},
        "status": "running", "scope": "pr", "cap": 4,
        "created_at_unix_ms": 1, "updated_at_unix_ms": 1,
        "nodes": [{
            "key": "fix", "title": "Fix it", "kind": "change", "status": status,
            "agent_id": "agent-2",
            "criteria": [{"key": "review", "kind": "review", "checkers": [
                {"worker": {"agent": "codex"}, "agent_id": "agent-3"},
                {"worker": {"agent": "claude"}, "agent_id": "agent-1"}
            ]}]
        }]
    }))
    .unwrap()
}

/// A mission whose node `fix` the worker in t2 works, with t1 in front.
fn mission_runtime() -> Runtime {
    let mut runtime = live(session("w-order:t1", Some("idle")));
    runtime.missions.book.missions.push(mission("working"));
    runtime.save_missions();
    runtime
}

fn set_node(runtime: &mut Runtime, status: crate::missions::NodeStatus) {
    runtime.missions.book.missions[0].nodes[0].status = status;
    runtime.save_missions();
}

pub(super) fn marks(runtime: &Runtime) -> Vec<String> {
    runtime
        .missions
        .sleep_marks
        .iter()
        .map(|mark| mark.agent_id.clone())
        .collect()
}

/// B8, B9, B12: a node that finishes marks its worker and its checkers,
/// never the Conductor; the next minute ends the worker that rests off
/// screen, and the mark is spent only when the end lands, so a wake after
/// it does not put the worker to sleep again.
#[test]
fn a_finished_nodes_worker_sleeps_once() {
    let mut runtime = mission_runtime();
    assert!(marks(&runtime).is_empty());
    set_node(&mut runtime, crate::missions::NodeStatus::Done);
    assert_eq!(marks(&runtime), ["agent-2", "agent-3"]);
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
    // The checker has no pane: it can never sleep here.
    assert_eq!(marks(&runtime), ["agent-2"]);
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(marks(&runtime), ["agent-2"], "its end still runs");
    runtime.ingest_agent_sleep_end(WORKER, Ok(4));
    assert!(marks(&runtime).is_empty());
    // It wakes, and the same finish asks nothing again.
    runtime.snapshot.ui_state.agent_sleep.records.remove(WORKER);
    runtime.missions.book.missions[0].nodes[0].line = Some("merged".into());
    runtime.save_missions();
    assert!(
        marks(&runtime).is_empty(),
        "a save of the same finish marks nothing"
    );
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), None);
}

/// with-hide/hide#2627: a finished node's worker that a letter waits for
/// keeps its mark and stays awake; once the letter is taken in, the next
/// minute puts it to sleep.
#[test]
fn a_finished_nodes_worker_a_letter_waits_for_sleeps_once_it_is_taken_in() {
    let mut runtime = mission_runtime();
    let id = letter(&mut runtime, WORKER, "request");
    set_node(&mut runtime, crate::missions::NodeStatus::Done);
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), None, "a letter waits for it");
    assert_eq!(marks(&runtime), ["agent-2"], "it keeps its mark");
    edit_letter(&mut runtime, &id, |letter| letter.state = State::Delivered);
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
}

/// D-19: an end refused because the agent took a turn keeps the mark, and
/// the next minute tries again despite the hour a refused end waits.
#[test]
fn a_refused_mission_sleep_is_tried_again_the_next_minute() {
    let mut runtime = mission_runtime();
    set_node(&mut runtime, crate::missions::NodeStatus::Dropped);
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    runtime.ingest_agent_sleep_end(WORKER, Err(EndError::Busy("busy".into())));
    assert_eq!(phase(&runtime, WORKER), None);
    assert!(marks(&runtime).contains(&"agent-2".to_owned()));
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
}

/// B10: a worker that works or is on the operator's screen keeps its mark,
/// and a node opened again before it rests drops it.
#[test]
fn a_busy_or_shown_worker_waits_and_a_reopened_node_drops_its_marks() {
    let mut runtime = live(session("w-order:t1", Some("working")));
    runtime.missions.book.missions.push(mission("working"));
    runtime.save_missions();
    set_node(&mut runtime, crate::missions::NodeStatus::Done);
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), None);
    assert!(marks(&runtime).contains(&"agent-2".to_owned()));
    show(&mut runtime, session("w-order:t1", Some("idle")));
    visit(&mut runtime, "w-order:t2");
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), None, "on the operator's screen");
    assert!(marks(&runtime).contains(&"agent-2".to_owned()));
    set_node(&mut runtime, crate::missions::NodeStatus::Working);
    assert!(marks(&runtime).is_empty());
}

/// B9: a merged pull request finishes its node for its agents, and so does
/// the mission's close.
#[test]
fn a_merged_pull_request_or_a_closed_mission_finishes_the_node() {
    let mut runtime = mission_runtime();
    let node = &mut runtime.missions.book.missions[0].nodes[0];
    node.prs = vec![7];
    node.pr_seen = vec![crate::missions::PrSeen {
        number: 7,
        merged: true,
        ..Default::default()
    }];
    runtime.save_missions();
    assert_eq!(marks(&runtime), ["agent-2", "agent-3"]);
    let mut runtime = mission_runtime();
    runtime.missions.book.missions[0].status = crate::missions::MissionStatus::Cancelled;
    runtime.save_missions();
    assert_eq!(marks(&runtime), ["agent-2", "agent-3"]);
}

/// Operator decision 2026-12-04: an open mission's Conductor moves its
/// mission on, so memory pressure takes it only once no other agent on the
/// machine can sleep, though it rested as long as its worker and its pane
/// comes first by id, and the hours never take it until its mission closes.
/// Both rest off screen, behind a third tab in front.
#[test]
fn an_open_missions_conductor_sleeps_last_under_pressure_and_never_by_the_hours() {
    let resting = || {
        let tabs = [TABS[0], TABS[1], "w-order:t3"];
        let mut runtime = live(session_with(&tabs, tabs[2], "idle", Some("idle")));
        runtime.missions.book.missions.push(mission("working"));
        runtime.save_missions();
        assert!(
            runtime
                .agent_sleep_on_screen(None)
                .is_disjoint(&[LEAD, WORKER].map(str::to_owned).into_iter().collect())
        );
        runtime
    };
    let start = unix_milliseconds();

    let mut runtime = resting();
    let at = start + 40 * MINUTE;
    pressure(&mut runtime, MemoryPressure::Warning, at);
    runtime.tick_agent_sleep(at);
    assert_eq!(phase(&runtime, LEAD), None, "the Conductor is passed over");
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
    assert!(runtime.ingest_agent_sleep_end(WORKER, Ok(4)));
    let at = at + MINUTE;
    pressure(&mut runtime, MemoryPressure::Warning, at);
    runtime.tick_agent_sleep(at);
    assert_eq!(
        phase(&runtime, LEAD),
        Some(SleepPhase::Ending),
        "with no other agent left, pressure takes the Conductor"
    );

    let mut runtime = resting();
    let day = start + 25 * 60 * MINUTE;
    runtime.tick_agent_sleep(day);
    assert_eq!(
        phase(&runtime, LEAD),
        None,
        "the hours never take a Conductor"
    );
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
    runtime.missions.book.missions[0].status = crate::missions::MissionStatus::Done;
    runtime.save_missions();
    runtime.tick_agent_sleep(day + MINUTE);
    assert_eq!(
        phase(&runtime, LEAD),
        Some(SleepPhase::Ending),
        "its mission closed, it sleeps by the hours"
    );
}

/// B11: with sleep set to Off, a finish puts nothing to sleep.
#[test]
fn a_finish_sleeps_nothing_while_sleep_is_off() {
    let mut runtime = mission_runtime();
    runtime.snapshot.ui_state.agent_sleep_after_hours = None;
    set_node(&mut runtime, crate::missions::NodeStatus::Done);
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), None);
    assert!(marks(&runtime).is_empty());
}

/// Which kind of mark each marked agent carries: `mission`, `plan` or
/// `report`.
pub(super) fn origins(runtime: &Runtime) -> Vec<(String, &'static str)> {
    runtime
        .missions
        .sleep_marks
        .iter()
        .map(|mark| (mark.agent_id.clone(), mark.origin.trigger()))
        .collect()
}

/// A delegated child's report to its parent puts it to sleep at the next
/// minute it rests off screen, long before its idle hours, while its parent
/// stays awake; the mark is spent when the end lands, so a wake does not
/// put it to sleep again for the same report, and a request wakes it. Its
/// next report marks it again.
#[test]
fn a_childs_report_puts_it_to_sleep_at_the_next_minute_and_once() {
    let mut runtime = live(session("w-order:t1", Some("idle")));
    assert!(marks(&runtime).is_empty());
    letter_from(&mut runtime, WORKER, LEAD, "report");
    assert_eq!(origins(&runtime), [("agent-2".to_owned(), "report")]);
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
    assert_eq!(phase(&runtime, LEAD), None, "the parent stays awake");
    runtime.ingest_agent_sleep_end(WORKER, Ok(4));
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Sleeping));
    assert!(marks(&runtime).is_empty());

    // The parent's request wakes it.
    letter(&mut runtime, WORKER, "request");
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
    // It is back, and the same report does not put it to sleep again.
    runtime.snapshot.ui_state.agent_sleep.records.remove(WORKER);
    let ledger = runtime.delivery_state().unwrap();
    runtime.publish_delivery(ledger, true);
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), None);
    letter_from(&mut runtime, WORKER, LEAD, "report");
    assert_eq!(marks(&runtime), ["agent-2"]);
}

/// A reported child that works, asks the operator or is on the operator's
/// screen keeps its mark and stays awake, and sleeps once it rests off
/// screen.
#[test]
fn a_reported_child_that_works_asks_or_is_shown_sleeps_only_once_it_rests() {
    let mut runtime = live(session("w-order:t1", Some("working")));
    letter_from(&mut runtime, WORKER, LEAD, "report");
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), None, "it works");
    show(&mut runtime, session("w-order:t1", Some("blocked")));
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), None, "it asks the operator");
    show(&mut runtime, session("w-order:t1", Some("idle")));
    visit(&mut runtime, "w-order:t2");
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(
        phase(&runtime, WORKER),
        None,
        "it is on the operator's screen"
    );
    assert_eq!(marks(&runtime), ["agent-2"]);
    visit(&mut runtime, "w-order:t1");
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
}

/// A reported child whose own child still works waits for it: the
/// grandchild's report must reach an awake parent.
#[test]
fn a_reported_child_waits_for_its_own_working_child() {
    const TABS3: [&str; 3] = ["w-order:t1", "w-order:t2", "w-order:t3"];
    const GRANDCHILD: &str = "w-order:t3:p";
    let three = |grandchild: &str| {
        let mut payload = tab_order_payload(CHECKOUT, &TABS3, &TABS3, "w-order:t1");
        let mut two = session("w-order:t1", Some("idle"));
        // The worker is the lead's child, one level down, as a delegated
        // child is.
        let worker = two
            .agents
            .iter_mut()
            .find(|agent| agent.pane_id.as_deref() == Some(WORKER))
            .unwrap();
        worker.spawned_from_pane_id = Some(LEAD.into());
        worker.declared_parent_session = crate::engine::tokens::session_digest(&native(LEAD));
        payload.agents.extend(two.agents);
        let owned: SessionSnapshotPayload =
            crate::sidebar::owned_label_fixture(serde_json::json!({ "agents": [{
                "id": "grandchild", "pane_id": GRANDCHILD, "agent": "claude",
                "agent_status": grandchild, "state_change_seq": 7, "cwd": CHECKOUT,
                "agent_session": {"kind": "id", "value": native(GRANDCHILD)},
                "lineage_session": crate::engine::tokens::session_digest(&native(GRANDCHILD)),
                "spawned_from_pane_id": WORKER,
                "declared_parent_session": crate::engine::tokens::session_digest(&native(WORKER)),
            }]}))
            .unwrap();
        payload.agents.extend(owned.agents);
        payload
    };
    let mut runtime = live(three("working"));
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    ledger
        .agents
        .push(registration("agent-3", GRANDCHILD, Some("agent-2")));
    ledger.next_id = 4;
    runtime.publish_delivery(Arc::new(ledger), true);
    show(&mut runtime, three("working"));
    let depth = |runtime: &Runtime, pane: &str| {
        runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|agent| agent.pane_id == pane)
            .map(|agent| agent.lineage_depth)
    };
    assert_eq!(depth(&runtime, WORKER), Some(1));
    assert_eq!(depth(&runtime, GRANDCHILD), Some(2));
    letter_from(&mut runtime, WORKER, LEAD, "report");
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), None, "its child works");
    assert_eq!(marks(&runtime), ["agent-2"]);
    show(&mut runtime, three("idle"));
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
}

/// The child's next letter to its parent that is not a report, or a
/// `request` or `block` sent to it before it sleeps, drops its report's
/// mark, and so does any letter of the parent's while the child waits on
/// its answer; another letter to it (a report or a progress) leaves it.
#[test]
fn a_later_letter_drops_a_reports_mark_before_the_child_sleeps() {
    let mut runtime = live(session("w-order:t1", Some("working")));
    for kind in ["progress", "reply", "request", "block"] {
        letter_from(&mut runtime, WORKER, LEAD, "report");
        assert_eq!(marks(&runtime), ["agent-2"]);
        letter_from(&mut runtime, WORKER, LEAD, kind);
        assert!(marks(&runtime).is_empty(), "its {kind} to its parent");
    }
    for kind in ["request", "block"] {
        letter_from(&mut runtime, WORKER, LEAD, "report");
        letter(&mut runtime, WORKER, kind);
        assert!(marks(&runtime).is_empty(), "a {kind} to it");
    }
    // The child's requests above still wait on its parent's answer, which
    // any letter of the parent's is (`Ledger::wakes`): a child that waits
    // on no answer of its parent keeps its mark through a report or a
    // progress letter, and loses it to the answer its request waits on.
    let mut runtime = live(session("w-order:t1", Some("working")));
    letter_from(&mut runtime, WORKER, LEAD, "report");
    let report = letter(&mut runtime, WORKER, "report");
    let progress = letter(&mut runtime, WORKER, "progress");
    assert_eq!(marks(&runtime), ["agent-2"]);
    // Taken in first: a letter still waiting for the child when it asks
    // would be its request's answer at once (`mailbox::link_answers`).
    for id in [&report, &progress] {
        edit_letter(&mut runtime, id, |letter| {
            letter.state = State::Delivered;
            letter.hook_confirmed = Some(true);
        });
    }
    letter_from(&mut runtime, WORKER, LEAD, "request");
    letter_from(&mut runtime, WORKER, LEAD, "report");
    assert_eq!(marks(&runtime), ["agent-2"]);
    letter(&mut runtime, WORKER, "progress");
    assert!(
        marks(&runtime).is_empty(),
        "the answer its request waits on"
    );
}

/// The parent's `hide letter reply` to its child's report, which waited on
/// no answer, wakes the child Hide put to sleep after that report, while a
/// report of the parent's to it waits for the next wake (B3): a reply
/// answers what its recipient said, so it reaches the child asleep as it
/// would awake (the incident of mission-174, 2026-12-21: a worker's report
/// asked for a decision, it slept 26 seconds later, and its Conductor's
/// reply waited four hours).
#[test]
fn a_reply_to_its_report_wakes_the_child_that_report_put_to_sleep() {
    let mut runtime = live(session("w-order:t1", Some("idle")));
    let report = letter_from(&mut runtime, WORKER, LEAD, "report");
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    runtime.ingest_agent_sleep_end(WORKER, Ok(4));
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Sleeping));
    letter(&mut runtime, WORKER, "report");
    runtime.drive_letter_wakes();
    assert_eq!(
        phase(&runtime, WORKER),
        Some(SleepPhase::Sleeping),
        "a report to it"
    );
    reply(&mut runtime, LEAD, &report);
    assert!(runtime.drive_letter_wakes());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
}

/// The parent's reply to its child's report, landing before the child
/// sleeps, drops the report's mark, so the child reads it awake; a report
/// of the parent's to it leaves the mark.
#[test]
fn a_reply_to_its_report_before_the_child_sleeps_keeps_it_awake() {
    let mut runtime = live(session("w-order:t1", Some("working")));
    let report = letter_from(&mut runtime, WORKER, LEAD, "report");
    letter(&mut runtime, WORKER, "report");
    assert_eq!(marks(&runtime), ["agent-2"], "a report to it");
    reply(&mut runtime, LEAD, &report);
    assert!(marks(&runtime).is_empty());
    show(&mut runtime, session("w-order:t1", Some("idle")));
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), None);
}

/// The parent's reply to its child's report, landing while the child's end
/// still runs, wakes it once that end lands, and once only.
#[test]
fn a_reply_to_its_report_while_the_child_falls_asleep_wakes_it_once() {
    let mut runtime = live(session("w-order:t1", Some("idle")));
    let report = letter_from(&mut runtime, WORKER, LEAD, "report");
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
    reply(&mut runtime, LEAD, &report);
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
    runtime.ingest_agent_sleep_end(WORKER, Ok(4));
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
    runtime.drive_letter_wakes();
    assert_eq!(runtime.letter_wakes_running(), 1);
    // Awake again and asleep once more, with nobody having read it: the
    // same reply starts no second wake.
    runtime.snapshot.ui_state.agent_sleep.records.remove(WORKER);
    runtime.letter_wakes.touch();
    runtime.drive_letter_wakes();
    runtime
        .snapshot
        .ui_state
        .agent_sleep
        .records
        .insert(WORKER.into(), record(WORKER));
    runtime.letter_wakes.touch();
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Sleeping));
}

/// Letters that land in one save are read in the order they were sent: a
/// report then a progress leaves the child unmarked, a progress then a
/// report marks it.
#[test]
fn letters_saved_together_are_read_in_the_order_they_were_sent() {
    let mut runtime = live(session("w-order:t1", Some("working")));
    letters_from(
        &mut runtime,
        &[(WORKER, LEAD, "report"), (WORKER, LEAD, "progress")],
    );
    assert!(marks(&runtime).is_empty());
    letters_from(
        &mut runtime,
        &[(WORKER, LEAD, "progress"), (WORKER, LEAD, "report")],
    );
    assert_eq!(marks(&runtime), ["agent-2"]);
}

/// The operator's Done on a person's turn the child declared after its
/// report would wake it asleep, so it drops the report's mark as a
/// `request` does; another report of the operator's leaves it.
#[test]
fn the_operators_done_on_a_childs_turn_drops_its_reports_mark() {
    use crate::coordination::human_turn::HumanKind;
    let mut runtime = live(session("w-order:t1", Some("working")));
    letter_from(&mut runtime, WORKER, LEAD, "report");
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    crate::coordination::apply(
        &mut ledger,
        &actor(WORKER),
        &crate::coordination::Mutation::AskHuman {
            turn: Some((HumanKind::Auth, "github.com/login".into())),
        },
        unix_milliseconds(),
    )
    .unwrap();
    runtime.publish_delivery(Arc::new(ledger), true);
    assert_eq!(marks(&runtime), ["agent-2"], "its turn alone drops nothing");
    let operator = |runtime: &mut Runtime, intent: &str| {
        let mut ledger = (*runtime.delivery_state().unwrap()).clone();
        let letter = crate::delivery::mailbox::send(
            &mut ledger,
            &Actor::operator(crate::node::TEST_NODE),
            &actor(WORKER),
            intent,
            "운영자가 처리함: 인증",
            "report",
            None,
            unix_milliseconds(),
        )
        .unwrap();
        runtime.publish_delivery(Arc::new(ledger), true);
        letter
    };
    let comment = operator(&mut runtime, "view-feedback:1");
    assert!(!comment.wakes_a_sleeper());
    assert_eq!(marks(&runtime), ["agent-2"], "a View's comment");
    let turn = runtime
        .delivery_state()
        .unwrap()
        .human_turns
        .values()
        .next()
        .unwrap()
        .clone();
    let done = operator(
        &mut runtime,
        &crate::coordination::human_turn::done_intent(&turn),
    );
    assert!(done.wakes_a_sleeper());
    assert!(marks(&runtime).is_empty(), "the operator's Done");
}

/// A reported child whose pull request's checks still run is at work: it
/// keeps its mark and stays awake, and sleeps at the minute after its
/// checks end.
#[test]
fn a_reported_child_sleeps_once_its_pull_requests_checks_end() {
    use crate::labels::overlay::LabelOverlay;
    use crate::labels::store::PaneRecord;
    use crate::model::{AgentWait, PullRequestChecks};
    let mut runtime = live(session("w-order:t1", Some("idle")));
    // The worker's session opened pull request #7, which its row links.
    let mut facts = crate::labels::facts::SessionFacts::default();
    facts.created_prs = vec![crate::labels::facts::CreatedPr {
        repository: "acme/app".to_owned(),
        number: 7,
        sighted_at_unix_ms: 5,
    }];
    let records = [(
        WORKER.to_owned(),
        PaneRecord {
            owner: hide_session::label_reference_token("claude", "id", &native(WORKER)),
            facts,
            ..PaneRecord::default()
        },
    )];
    runtime.set_label_overlay(LabelOverlay::of_records(
        records.iter().map(|(pane, record)| (pane, record)),
        true,
        true,
    ));
    let mut pull_request = crate::model::PullRequestSnapshot {
        reference: None,
        closing_issues: Vec::new(),
        title: "Fix the parser".to_owned(),
        checks: PullRequestChecks::Pending,
        number: 7,
        head_branch: "fix/parser".to_owned(),
        base_branch: "main".to_owned(),
        url: "https://github.com/acme/app/pull/7".to_owned(),
        badge: crate::model::PullRequestBadge::Open,
        review: None,
        is_draft: false,
        merged_at_unix_ms: None,
        updated_at_unix_ms: Some(10),
        created_at_unix_ms: Some(5),
        closed_at_unix_ms: None,
        head_oid: None,
        cross_repository: false,
        work: Default::default(),
    };
    pull_request.work.running_checks = 2;
    let github = |pull_request: &crate::model::PullRequestSnapshot| crate::model::GithubSnapshot {
        projects: vec![crate::model::GithubProjectSnapshot {
            root_path: "/work/app".to_owned(),
            status: crate::model::GithubStatusSnapshot {
                available: true,
                ..Default::default()
            },
            pull_requests: vec![pull_request.clone()],
            pull_requests_read: true,
            ..Default::default()
        }],
    };
    runtime.ingest_github(github(&pull_request));
    show(&mut runtime, session("w-order:t1", Some("idle")));
    let wait = |runtime: &Runtime| {
        runtime
            .snapshot
            .navigator
            .agents
            .iter()
            .find(|agent| agent.pane_id == WORKER)
            .and_then(|agent| agent.wait)
    };
    assert_eq!(wait(&runtime), Some(AgentWait::Checks));
    letter_from(&mut runtime, WORKER, LEAD, "report");
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), None, "its checks run");
    assert_eq!(marks(&runtime), ["agent-2"]);

    pull_request.checks = PullRequestChecks::Passing;
    pull_request.work.running_checks = 0;
    runtime.ingest_github(github(&pull_request));
    assert_eq!(wait(&runtime), None);
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
}

/// Only a delegated child is marked by its report: a root (an agent with
/// no parent, as every spawn beside its caller is) and an open mission's
/// Conductor are not, and a report to an agent that is not the sender's
/// parent marks nothing either.
#[test]
fn a_report_marks_only_a_delegated_child_and_never_a_conductor() {
    let mut runtime = live(session("w-order:t1", Some("idle")));
    letter_from(&mut runtime, LEAD, WORKER, "report");
    assert!(marks(&runtime).is_empty(), "a root");
    // A report to anyone but its parent.
    let parent = |runtime: &mut Runtime, parent: &str| {
        let mut ledger = (*runtime.delivery_state().unwrap()).clone();
        ledger.agents[1].parent = Some(parent.into());
        runtime.publish_delivery(Arc::new(ledger), true);
    };
    parent(&mut runtime, "agent-9");
    letter_from(&mut runtime, WORKER, LEAD, "report");
    assert!(marks(&runtime).is_empty(), "not its parent");
    parent(&mut runtime, "agent-1");
    // agent-2 reports to its parent while it conducts an open mission.
    let mut conducting = mission("working");
    conducting.conductor.agent_id = Some("agent-2".into());
    conducting.conductor.actor = actor(WORKER);
    runtime.missions.book.missions.push(conducting);
    runtime.save_missions();
    letter_from(&mut runtime, WORKER, LEAD, "report");
    assert!(marks(&runtime).is_empty(), "a Conductor");
    // Once it conducts nothing, its report to its parent marks it.
    runtime.missions.book.missions.clear();
    runtime.save_missions();
    letter_from(&mut runtime, WORKER, LEAD, "report");
    assert_eq!(marks(&runtime), ["agent-2"]);
}

/// A node worker's report to its Conductor is the node's conclusion while
/// the Conductor gives it none (with-hide/hide#2637): the report's first
/// line that says anything, replaced by the next report and kept with the
/// book; a letter of another kind leaves it.
#[test]
fn a_node_workers_report_to_its_conductor_sets_the_nodes_conclusion() {
    let mut runtime = mission_runtime();
    let send = |runtime: &mut Runtime, kind: &str, body: &str| {
        let mut ledger = (*runtime.delivery_state().unwrap()).clone();
        let intent = format!("node-{kind}-{}", ledger.next_id);
        crate::delivery::mailbox::send(
            &mut ledger,
            &actor(WORKER),
            &actor(LEAD),
            &intent,
            body,
            kind,
            None,
            unix_milliseconds(),
        )
        .unwrap();
        runtime.publish_delivery(Arc::new(ledger), true);
    };
    let conclusion = |runtime: &mut Runtime| {
        runtime.refresh_missions();
        runtime.snapshot.missions.items[0].nodes[0].reported.clone()
    };
    send(&mut runtime, "progress", "Halfway through the spike");
    assert_eq!(conclusion(&mut runtime), None);
    send(
        &mut runtime,
        "report",
        "\n  \nGuest nodes work; only long macOS paths failed\n\nSix runs, see results.md",
    );
    assert_eq!(
        conclusion(&mut runtime).as_deref(),
        Some("Guest nodes work; only long macOS paths failed")
    );
    send(
        &mut runtime,
        "report",
        "Shorter names fixed the macOS paths",
    );
    assert_eq!(
        conclusion(&mut runtime).as_deref(),
        Some("Shorter names fixed the macOS paths")
    );
    let saved = runtime.missions.book.missions[0].node_record(0);
    assert_eq!(saved["reported"], "Shorter names fixed the macOS paths");
}

/// The ledger a runtime starts on is the baseline: a report it already
/// holds marks nothing, so a restart does not put to sleep children that
/// reported days ago or were woken since; a report sent after the start
/// does.
#[test]
fn a_restart_marks_nothing_for_a_report_the_ledger_already_held() {
    let mut runtime = live(session("w-order:t1", Some("idle")));
    letter_from(&mut runtime, WORKER, LEAD, "report");
    // What a restart reads back: the marks are gone and the saved ledger
    // is the one the runtime starts on.
    runtime.missions.sleep_marks.clear();
    let ledger = runtime.delivery_state().unwrap();
    runtime.publish_delivery(ledger, true);
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert!(marks(&runtime).is_empty());
    assert_eq!(phase(&runtime, WORKER), None);
    letter_from(&mut runtime, WORKER, LEAD, "report");
    assert_eq!(marks(&runtime), ["agent-2"]);
}

/// A node's finish takes the place of its worker's report mark, so a later
/// letter that would drop a report's mark leaves the finished node's; with
/// sleep Off a report puts nothing to sleep.
#[test]
fn a_nodes_finish_keeps_the_mark_a_later_letter_would_drop() {
    let mut runtime = mission_runtime();
    letter_from(&mut runtime, WORKER, LEAD, "report");
    assert_eq!(origins(&runtime), [("agent-2".to_owned(), "report")]);
    set_node(&mut runtime, crate::missions::NodeStatus::Done);
    assert_eq!(
        origins(&runtime),
        [
            ("agent-2".to_owned(), "mission"),
            ("agent-3".to_owned(), "mission")
        ]
    );
    letter_from(&mut runtime, WORKER, LEAD, "progress");
    assert_eq!(marks(&runtime), ["agent-2", "agent-3"]);

    let mut runtime = live(session("w-order:t1", Some("idle")));
    runtime.snapshot.ui_state.agent_sleep_after_hours = None;
    letter_from(&mut runtime, WORKER, LEAD, "report");
    runtime.sleep_finished_mission_agents(unix_milliseconds());
    assert_eq!(phase(&runtime, WORKER), None);
    assert!(marks(&runtime).is_empty());
}

fn sleep_command(runtime: &mut Runtime, id: &str) -> Result<serde_json::Value, String> {
    let context = runtime
        .workspace_control_query(crate::node::TEST_NODE, LEAD, Query::Info)
        .unwrap()
        .context;
    runtime
        .agent_sleep_command(crate::node::TEST_NODE, LEAD, &context, id, None)
        .map(|(answer, _)| answer)
}

/// B14: the parent puts its resting child to sleep and asking again
/// answers the same; B15: a refusal says why and changes nothing.
#[test]
fn hide_agent_sleep_answers_its_state_and_refuses_with_a_reason() {
    let (mut runtime, _views) = views(live(session("w-order:t1", Some("working"))));
    assert_eq!(
        sleep_command(&mut runtime, "agent-2").unwrap_err(),
        "agent_sleep_working"
    );
    show(&mut runtime, session("w-order:t1", Some("idle")));
    visit(&mut runtime, "w-order:t2");
    assert_eq!(
        sleep_command(&mut runtime, "agent-2").unwrap_err(),
        "agent_sleep_on_screen"
    );
    assert_eq!(phase(&runtime, WORKER), None);
    visit(&mut runtime, "w-order:t1");
    assert_eq!(
        sleep_command(&mut runtime, "agent-2").unwrap()["state"],
        "ending"
    );
    assert_eq!(
        sleep_command(&mut runtime, "agent-2").unwrap()["state"],
        "ending"
    );
    runtime.ingest_agent_sleep_end(WORKER, Ok(4));
    assert_eq!(
        sleep_command(&mut runtime, "agent-2").unwrap()["state"],
        "asleep"
    );
    assert_eq!(
        sleep_command(&mut runtime, "agent-9").unwrap_err(),
        "agent_unavailable"
    );
}

/// D-20: only the agent itself or its parent may put it to sleep.
#[test]
fn hide_agent_sleep_takes_only_the_agent_or_its_parent() {
    let (mut runtime, _views) = views(live(session("w-order:t1", Some("idle"))));
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    // The worker's parent is someone else.
    ledger.agents[1].parent = Some("agent-7".into());
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    assert_eq!(
        sleep_command(&mut runtime, "agent-2").unwrap_err(),
        "parent_authority_required"
    );
    assert_eq!(phase(&runtime, WORKER), None);
}

/// D-20, PRD letters-missions-simplify D-24: binding an agent to a node
/// gives the Conductor no say over it: an operator's root it binds as a
/// worker still refuses the Conductor's sleep.
#[test]
fn hide_agent_sleep_refuses_a_conductor_that_only_binds_the_agent() {
    let (mut runtime, _views) = views(live(session("w-order:t1", Some("idle"))));
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    ledger.agents[1].parent = None;
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    runtime.missions.book.missions.push(mission("working"));
    runtime.save_missions();
    assert_eq!(
        sleep_command(&mut runtime, "agent-2").unwrap_err(),
        "parent_authority_required"
    );
    assert_eq!(phase(&runtime, WORKER), None);
}

/// D-20, PRD letters-missions-simplify D-24, B2: the agent that took the
/// worker's pane over answers to the worker's Conductor
/// (`coordination::succeed` gives it the parent), so the Conductor puts it
/// to sleep as it would the worker.
#[test]
fn hide_agent_sleep_takes_a_workers_successor_from_its_conductor() {
    let (mut runtime, _views) = views(live(session("w-order:t1", Some("idle"))));
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    // The worker's pane ran another conversation before this one.
    let mut next = ledger.agents[1].clone();
    next.id = String::new();
    next.parent = None;
    ledger.agents[1].actor.session = Some("earlier-session".into());
    ledger.agents[1].session = "earlier-session".into();
    let successions = std::collections::BTreeMap::from([(
        "agent-2".to_owned(),
        crate::coordination::Succession { successor: next },
    )]);
    let succeeded = crate::coordination::succeed(
        &mut ledger,
        &successions,
        1,
        &crate::coordination::Held::default(),
    );
    let successor = succeeded[0].1.clone();
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    assert_eq!(
        sleep_command(&mut runtime, &successor).unwrap()["state"],
        "ending"
    );
}

/// PRD hide-plan-delegate B6: a `request` that would wake a sleeping plan
/// child, or a reply to its `report` or `request`, while its main's plans
/// already have three children awake is refused before the store keeps it;
/// with a place free, as a `report` that wakes no one, or as a retry of a
/// reply the store kept, the letter goes as before.
#[test]
fn a_letter_waking_a_sleeping_plan_child_past_its_mains_cap_is_refused() {
    let (mut runtime, _views) = views(sleepers(&[WORKER]));
    show(&mut runtime, session("w-order:t1", None));
    let lead = crate::links::ledger::SessionIdentity {
        device_id: crate::node::TEST_NODE.into(),
        agent: "claude".into(),
        session_id: native(LEAD),
    };
    let handed = |ledger: &mut Ledger, step: &str, child: &str| {
        let link = crate::coordination::PlanLink {
            plan: "1000".into(),
            step: step.into(),
            attempt: 1,
            parent_session: lead.clone(),
        };
        let mut record: crate::coordination::SpawnRecord =
            serde_json::from_value(serde_json::json!({
                "id": format!("spawn-{step}"), "parent": "agent-1",
                "intent": crate::coordination::plan_intent(&link), "name": step, "kind": "claude",
                "repo": CHECKOUT, "branch": step, "requested_path": null, "args": [],
                "path": null, "pane": null, "child": child, "completed": true,
            }))
            .unwrap();
        record.plan = Some(link);
        ledger.spawns.push(record);
    };
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    handed(&mut ledger, "asleep", "agent-2");
    for (step, child, pane) in [
        ("a", "agent-3", "w-order:t3:p"),
        ("b", "agent-4", "w-order:t4:p"),
    ] {
        ledger
            .agents
            .push(registration(child, pane, Some("agent-1")));
        handed(&mut ledger, step, child);
    }
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    let context = runtime
        .workspace_control_query(crate::node::TEST_NODE, LEAD, Query::Info)
        .unwrap()
        .context;
    let prepared = |runtime: &mut Runtime, command: crate::delivery::Command| {
        runtime
            .prepare_delivery(crate::node::TEST_NODE, LEAD, &context, None, command)
            .map(drop)
            .unwrap_err()
    };
    let send = |runtime: &mut Runtime, kind: &str| {
        prepared(
            runtime,
            crate::delivery::Command::Send {
                target: "agent-2".into(),
                intent: format!("wake-{kind}"),
                body: "Fix the next bug".into(),
                kind: kind.into(),
                now: false,
                force: false,
            },
        )
    };
    // The command `reply` writes, so its retry is one here.
    let answer = |runtime: &mut Runtime, id: &str| {
        prepared(
            runtime,
            crate::delivery::Command::Reply {
                id: id.into(),
                intent: format!("reply-{id}"),
                body: "Noted".into(),
                now: false,
            },
        )
    };
    let report = letter_from(&mut runtime, WORKER, LEAD, "report");
    let asked = letter_from(&mut runtime, WORKER, LEAD, "request");
    let full = crate::coordination::refusal("plan_delegate_full", "3");
    // Two awake: the woken child is the third, as the store would take it.
    assert_eq!(send(&mut runtime, "request"), "delivery_unavailable");
    for id in [&report, &asked] {
        assert_eq!(answer(&mut runtime, id), "delivery_unavailable");
    }
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    ledger
        .agents
        .push(registration("agent-5", "w-order:t5:p", Some("agent-1")));
    handed(&mut ledger, "c", "agent-5");
    runtime.delivery_ledger = Ok(Arc::new(ledger.clone()));
    assert_eq!(send(&mut runtime, "request"), full);
    assert_eq!(answer(&mut runtime, &report), full, "a reply to its report");
    assert_eq!(answer(&mut runtime, &asked), full, "a reply to its request");
    assert_eq!(send(&mut runtime, "report"), "delivery_unavailable");
    // The refused reply changed nothing, so the same command goes through
    // once a child ended.
    ledger.agents.last_mut().unwrap().ended = true;
    runtime.delivery_ledger = Ok(Arc::new(ledger.clone()));
    assert_eq!(answer(&mut runtime, &report), "delivery_unavailable");
    // A reply the store kept is answered again whatever the cap says.
    reply(&mut runtime, LEAD, &report);
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    ledger.agents.last_mut().unwrap().ended = false;
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    assert_eq!(answer(&mut runtime, &asked), full);
    assert_eq!(answer(&mut runtime, &report), "delivery_unavailable");
}

/// PRD hide-plan-delegate B5, B6: a child whose sleep is still ending holds
/// its place, for a waking letter as for a spawn, so one ending, one asleep
/// and two working leave no place to wake the sleeping one.
#[test]
fn a_child_still_ending_its_sleep_holds_its_place_against_a_waking_letter() {
    const ENDING: &str = "w-order:t3:p";
    let (mut runtime, _views) = views(sleepers(&[WORKER, ENDING]));
    show(&mut runtime, session("w-order:t1", None));
    // Its end still runs: the pane's record says so until the end lands.
    let mut ending = record(ENDING);
    ending.phase = SleepPhase::Ending;
    runtime
        .snapshot
        .ui_state
        .agent_sleep
        .records
        .insert(ENDING.into(), ending);
    let lead = crate::links::ledger::SessionIdentity {
        device_id: crate::node::TEST_NODE.into(),
        agent: "claude".into(),
        session_id: native(LEAD),
    };
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    for (step, child) in [
        ("asleep", "agent-2"),
        ("ending", "agent-3"),
        ("a", "agent-4"),
        ("b", "agent-5"),
    ] {
        let link = crate::coordination::PlanLink {
            plan: "1000".into(),
            step: step.into(),
            attempt: 1,
            parent_session: lead.clone(),
        };
        let mut record: crate::coordination::SpawnRecord =
            serde_json::from_value(serde_json::json!({
                "id": format!("spawn-{step}"), "parent": "agent-1",
                "intent": crate::coordination::plan_intent(&link), "name": step, "kind": "claude",
                "repo": CHECKOUT, "branch": step, "requested_path": null, "args": [],
                "path": null, "pane": null, "child": child, "completed": true,
            }))
            .unwrap();
        record.plan = Some(link);
        ledger.spawns.push(record);
    }
    for (child, pane) in [("agent-4", "w-order:t4:p"), ("agent-5", "w-order:t5:p")] {
        ledger
            .agents
            .push(registration(child, pane, Some("agent-1")));
    }
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    let context = runtime
        .workspace_control_query(crate::node::TEST_NODE, LEAD, Query::Info)
        .unwrap()
        .context;
    let report = letter_from(&mut runtime, ENDING, LEAD, "report");
    let prepared = |runtime: &mut Runtime, command: crate::delivery::Command| {
        runtime
            .prepare_delivery(crate::node::TEST_NODE, LEAD, &context, None, command)
            .map(drop)
            .unwrap_err()
    };
    assert_eq!(
        prepared(
            &mut runtime,
            crate::delivery::Command::Send {
                target: "agent-2".into(),
                intent: "wake-request".into(),
                body: "Fix the next bug".into(),
                kind: "request".into(),
                now: false,
                force: false,
            },
        ),
        crate::coordination::refusal("plan_delegate_full", "3")
    );
    // The one still ending holds its own place, so a letter to it asks for
    // no other and goes to the store.
    assert_eq!(
        prepared(
            &mut runtime,
            crate::delivery::Command::Reply {
                id: report,
                intent: "decided".into(),
                body: "Go on".into(),
                now: false,
            },
        ),
        "delivery_unavailable"
    );
}

/// One life in every answer: a registered agent Hide put to sleep reads
/// `asleep` with no connection in `hide agent show`, `hide agent list` and
/// `hide ps` alike; while its end still runs, and again once the engine lists an
/// agent in its pane, it reads `running`; an ended registration reads
/// `ended`, not asleep, even while its pane keeps the sleep record.
/// `hide agent list --live` lists it while asleep or running and not once
/// ended (with-hide/hide#2303).
#[test]
fn every_answer_reads_a_sleeping_agent_asleep_and_running_once_it_wakes() {
    use crate::delivery::answer::PsState;
    let root = tempfile::tempdir().unwrap();
    let (mut runtime, _views) = views(sleepers(&[WORKER]));
    show(&mut runtime, session("w-order:t1", None));
    let context = runtime
        .workspace_control_query(crate::node::TEST_NODE, LEAD, Query::Info)
        .unwrap()
        .context;
    let runtime = Arc::new(Mutex::new(runtime));
    let (_worker, client) = crate::delivery::worker::Worker::store(
        Arc::downgrade(&runtime),
        crate::handle::ChangeNotifier::noop(),
        root.path().join("delivery.sqlite3"),
    )
    .unwrap();
    runtime.lock().unwrap().install_delivery_client(client);
    let ask = |command| {
        let prepared = runtime
            .lock()
            .unwrap()
            .prepare_delivery(
                crate::node::TEST_NODE,
                LEAD,
                &context,
                None,
                crate::delivery::Command::Agents { command },
            )
            .unwrap();
        prepared.run(std::time::Duration::from_secs(10)).unwrap()
    };
    // What each answer says of the worker: show's and list's runtime and
    // connection, and the state `hide ps` gives it.
    let read = || {
        let shown = ask(crate::coordination::Command::Show {
            id: "agent-2".into(),
        });
        let list = ask(crate::coordination::Command::List {
            live: false,
            machine: None,
        });
        let listed = list["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == "agent-2")
            .unwrap();
        assert_eq!(
            (&shown["runtime"], &shown["connection"]),
            (&listed["runtime"], &listed["connection"])
        );
        // `hide agent list --live` lists it while it sleeps or runs and
        // leaves it out once it ended, and lists no ended agent.
        let live = ask(crate::coordination::Command::List {
            live: true,
            machine: None,
        });
        let live = live["items"].as_array().unwrap();
        assert!(live.iter().all(|item| item["runtime"] != "ended"));
        assert_eq!(
            live.iter().any(|item| item["id"] == "agent-2"),
            listed["runtime"] != "ended"
        );
        let ps = runtime
            .lock()
            .unwrap()
            .ps_rows(crate::node::TEST_NODE, LEAD)
            .unwrap()
            .answer(true);
        let state = ps
            .panes
            .iter()
            .filter_map(|pane| pane.agent.as_ref())
            .chain(&ps.agents)
            .find(|agent| agent.id.as_deref() == Some("agent-2"))
            .map(|agent| agent.state);
        (
            shown["runtime"].as_str().unwrap().to_owned(),
            shown["connection"].as_str().unwrap().to_owned(),
            state,
        )
    };
    let lives = |runtime: &Arc<Mutex<Runtime>>, phase: Option<SleepPhase>, session| {
        let mut guard = runtime.lock().unwrap();
        if let Some(phase) = phase {
            guard
                .snapshot
                .ui_state
                .agent_sleep
                .records
                .get_mut(WORKER)
                .unwrap()
                .phase = phase;
        }
        show(&mut guard, session);
    };
    assert_eq!(
        read(),
        (
            "asleep".into(),
            "disconnected".into(),
            Some(PsState::Asleep)
        )
    );
    // Waking, or a wake that failed, is still not running.
    for phase in [SleepPhase::Waking, SleepPhase::Failed] {
        lives(&runtime, Some(phase), session("w-order:t1", None));
        assert_eq!(
            read(),
            (
                "asleep".into(),
                "disconnected".into(),
                Some(PsState::Asleep)
            ),
            "{phase:?}"
        );
    }
    // The end still runs: so does the agent.
    lives(
        &runtime,
        Some(SleepPhase::Ending),
        session("w-order:t1", None),
    );
    let (life, connection, state) = read();
    assert_eq!(
        (life.as_str(), connection.as_str()),
        ("running", "connected")
    );
    assert_ne!(state, Some(PsState::Asleep));
    // Asleep again, then woken: the engine lists an agent in the pane.
    lives(
        &runtime,
        Some(SleepPhase::Sleeping),
        session("w-order:t1", None),
    );
    assert_eq!(read().0, "asleep");
    lives(&runtime, None, session("w-order:t1", Some("working")));
    assert_eq!(phase(&runtime.lock().unwrap(), WORKER), None);
    assert_eq!(
        read(),
        ("running".into(), "connected".into(), Some(PsState::Going))
    );
    // Ended while its pane keeps a sleep record: ended, not asleep.
    {
        let mut guard = runtime.lock().unwrap();
        guard
            .snapshot
            .ui_state
            .agent_sleep
            .records
            .insert(WORKER.into(), record(WORKER));
        let mut ledger = (*guard.delivery_state().unwrap()).clone();
        ledger
            .agents
            .iter_mut()
            .find(|record| record.id == "agent-2")
            .unwrap()
            .ended = true;
        guard.publish_delivery(Arc::new(ledger), true);
        show(&mut guard, session("w-order:t1", None));
    }
    assert_eq!(
        read(),
        ("ended".into(), "disconnected".into(), Some(PsState::Ended))
    );
}

/// A mission's node carries its worker's life from the same decision as
/// `hide agent show`: running, asleep once Hide puts it to sleep with nothing
/// else moving, and running again once it wakes. Asleep, the node's work is
/// a sleep, not a wait on its worker (PRD letters-missions-simplify B23).
#[test]
fn a_mission_node_reads_its_workers_sleep() {
    use crate::delivery::answer::Runtime as Life;
    use crate::runtime::missions::NodeWork;
    let mut runtime = mission_runtime();
    let life = |runtime: &mut Runtime| {
        runtime.refresh_missions();
        runtime.snapshot.missions.items[0].nodes[0].agent_runtime
    };
    assert_eq!(life(&mut runtime), Some(Life::Running));
    runtime
        .snapshot
        .ui_state
        .agent_sleep
        .records
        .insert(WORKER.into(), record(WORKER));
    assert_eq!(life(&mut runtime), Some(Life::Asleep));
    assert_eq!(
        runtime.snapshot.missions.items[0].nodes[0].work,
        Some(NodeWork::Asleep)
    );
    runtime.snapshot.ui_state.agent_sleep.records.remove(WORKER);
    assert_eq!(life(&mut runtime), Some(Life::Running));
}

/// What a node's worker was launched with is kept on the node for that
/// worker (the map's model and agent mark), along the paths that write the
/// pane's launch record: a spawn records it before the agent shows a session
/// and the agent pass fills the session in; a wake or a resume writes it with
/// the session already in, with nothing else moving. It is still named once
/// the pane's record is gone, is proven for a mission that closed first, and
/// is never taken from a later session in the same pane or from the same
/// pane id on another machine.
#[test]
fn a_node_keeps_the_launch_its_workers_own_session_was_started_with() {
    use crate::missions::{MissionStatus, NodeLaunch};
    const NAME: &str = "fix-worker";
    let mut runtime = mission_runtime();
    let launched = |runtime: &mut Runtime| {
        runtime.refresh_missions();
        runtime.snapshot.missions.items[0].nodes[0].launched.clone()
    };
    let opus = hide_agent_adapter::LaunchChoice {
        model: Some("opus".into()),
        effort: Some("high".into()),
    };
    let kept = |agent_id: &str| {
        Some(NodeLaunch {
            agent_id: agent_id.into(),
            agent: "claude".into(),
            profile: None,
            model: Some("opus".into()),
            effort: Some("high".into()),
        })
    };
    // The worker's row as the engine lists it under the spawn's name, before and
    // after its first turn reports the session.
    let named = |session_shown: bool| {
        let mut payload = session("w-order:t1", Some("idle"));
        let row = payload
            .agents
            .iter_mut()
            .find(|agent| agent.pane_id.as_deref() == Some(WORKER))
            .unwrap();
        row.name = Some(NAME.into());
        if !session_shown {
            row.agent_session = None;
            row.lineage_session = None;
        }
        payload
    };

    // The spawn keeps the choice before any session: nothing is proven.
    runtime.record_pane_launch(WORKER, "claude", NAME, &opus, None, None);
    show(&mut runtime, named(false));
    assert_eq!(
        runtime.snapshot.ui_state.pane_launches[WORKER].session,
        None
    );
    assert_eq!(launched(&mut runtime), None);
    // The first turn reports the session; the same pass fills it in and proves it.
    show(&mut runtime, named(true));
    assert_eq!(launched(&mut runtime), kept("agent-2"));
    assert_eq!(
        runtime.missions.book.missions[0].nodes[0].launched,
        kept("agent-2"),
        "kept in the book, which is saved"
    );
    // The pane's record goes: the node still names what ran.
    runtime.snapshot.ui_state.pane_launches.remove(WORKER);
    show(&mut runtime, session("w-order:t1", None));
    assert_eq!(launched(&mut runtime), kept("agent-2"));

    // A later session in the same pane is another registration, bound to the
    // node after the mission closed. Its resume writes the pane's record with
    // its session in, the only thing that moves: the next pass proves it.
    let later = native("w-order:t2:later");
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    let mut resumed = registration("agent-4", WORKER, Some("agent-1"));
    resumed.session = later.clone();
    ledger.agents.push(resumed);
    // The same pane id on another machine, in that very conversation.
    let mut elsewhere = registration("agent-5", WORKER, Some("agent-1"));
    elsewhere.machine = "mini".into();
    elsewhere.session = later.clone();
    ledger.agents.push(elsewhere);
    ledger.next_id = 6;
    runtime.publish_delivery(Arc::new(ledger), true);
    runtime.missions.book.missions[0].status = MissionStatus::Done;
    runtime.missions.book.missions[0].nodes[0].agent_id = Some("agent-4".into());
    runtime.save_missions();
    show(&mut runtime, session("w-order:t1", None));
    assert_eq!(
        launched(&mut runtime),
        None,
        "the earlier worker's launch is not the later one's"
    );
    runtime.put_pane_launch(WORKER, "claude", NAME, &opus, None, Some(&later));
    show(&mut runtime, session("w-order:t1", None));
    assert_eq!(launched(&mut runtime), kept("agent-4"));

    // The other machine's registration names the same pane id and session,
    // yet its pane is another: nothing is proven for it.
    runtime.missions.book.missions[0].nodes[0].agent_id = Some("agent-5".into());
    runtime.save_missions();
    show(&mut runtime, session("w-order:t1", None));
    assert_eq!(launched(&mut runtime), None);
}

/// A node keeps the profile its worker started with, by id with its name
/// then and never its account (PRD agent-profiles-phase2 B12, B23), as the
/// pane's launch record has it; a worker on the built-in default keeps none,
/// so its launch reads as one recorded before profiles.
#[test]
fn a_node_keeps_the_profile_its_worker_started_with() {
    const NAME: &str = "fix-worker";
    let mut runtime = mission_runtime();
    let work = crate::launch::LaunchProfile {
        id: hide_agent_adapter::ProfileId("p-work".into()),
        name: "work".into(),
        account: hide_agent_adapter::AccountKey::Folder("/accounts/work".into()),
    };
    runtime.record_pane_launch(
        WORKER,
        "claude",
        NAME,
        &Default::default(),
        Some(&work),
        None,
    );
    let mut payload = session("w-order:t1", Some("idle"));
    payload
        .agents
        .iter_mut()
        .find(|agent| agent.pane_id.as_deref() == Some(WORKER))
        .unwrap()
        .name = Some(NAME.into());
    show(&mut runtime, payload);
    runtime.refresh_missions();
    let launched = runtime.snapshot.missions.items[0].nodes[0]
        .launched
        .clone()
        .unwrap();
    assert_eq!(
        launched.profile,
        Some(crate::missions::NodeProfile {
            id: work.id.clone(),
            name: "work".into(),
        })
    );
    let kept = serde_json::to_value(&runtime.missions.book.missions[0].nodes[0].launched).unwrap();
    assert_eq!(
        kept["profile"],
        serde_json::json!({"id": "p-work", "name": "work"})
    );
    assert!(!kept.to_string().contains("/accounts/work"));
}

/// A node's worker plan is found by its registration's conversation (the
/// map's `n/m` and the panel's checklist), so it stays on a finished node
/// once the worker's pane is gone, and another conversation's plan is never
/// taken for it.
#[test]
fn a_finished_node_keeps_its_workers_plan_after_the_pane_closes() {
    let mut runtime = mission_runtime();
    let plan_of = |pane: &str, status: &str| -> crate::plans::Plan {
        serde_json::from_value(serde_json::json!({
            "session": {"device_id": crate::node::TEST_NODE, "agent": "claude", "session_id": native(pane)},
            "steps": [
                {"key": "a", "title": "Read it", "status": "done"},
                {"key": "b", "title": "Fix it", "depends_on": ["a"], "status": status}
            ],
            "created_at_unix_ms": 1, "updated_at_unix_ms": 1
        }))
        .unwrap()
    };
    // A plan written the way `hide task set` writes one: the book moves.
    let put = |runtime: &mut Runtime, plan: crate::plans::Plan| {
        runtime.plans.book.insert(plan.session.clone(), plan);
        runtime.plans.edit += 1;
    };
    let shown = |runtime: &mut Runtime| {
        runtime.refresh_missions();
        runtime.snapshot.missions.items[0].nodes[0]
            .plan
            .as_ref()
            .map(|plan| {
                (
                    plan.pane_id.clone(),
                    plan.progress.done,
                    plan.progress.total,
                )
            })
    };
    // Only the Conductor's plan is in the book: the worker has none.
    put(&mut runtime, plan_of(LEAD, "working"));
    assert_eq!(shown(&mut runtime), None);

    put(&mut runtime, plan_of(WORKER, "working"));
    assert_eq!(shown(&mut runtime), Some((WORKER.into(), 1, 2)));

    // The worker finishes its plan and the node, then its pane closes.
    put(&mut runtime, plan_of(WORKER, "done"));
    set_node(&mut runtime, crate::missions::NodeStatus::Done);
    show(&mut runtime, session("w-order:t1", None));
    assert_eq!(shown(&mut runtime), Some((WORKER.into(), 2, 2)));
}

/// A gate's 👤 pin stands on the steps bar where the plan put it, decided by
/// the core for both screens (`GateView::pin`): right after the step it
/// names, before the first cell for a start gate and after the last for an
/// end gate with none; once the worker puts its own plan up, which the bar
/// then draws, it stays after the same step, a dropped step being no cell,
/// and stands after the last cell of a plan shorter than the place.
#[test]
fn a_gates_pin_stays_on_its_step_when_the_worker_puts_its_plan_up() {
    use crate::missions::GateWhen;
    let mut runtime = mission_runtime();
    runtime.missions.book.missions[0].blueprint.nodes[0].steps = ["core", "card", "capture", "PR"]
        .map(str::to_owned)
        .to_vec();
    let gate = |runtime: &mut Runtime, when: GateWhen, after: Option<u32>| {
        crate::mission_criteria::set_gate(
            &mut runtime.missions.book.missions[0].nodes[0].criteria,
            Some(("the card", when, after)),
        );
        runtime.save_missions();
        runtime.refresh_missions();
        runtime.snapshot.missions.items[0].nodes[0]
            .gate
            .as_ref()
            .and_then(|gate| gate.pin)
    };
    assert_eq!(gate(&mut runtime, GateWhen::End, Some(3)), Some(3));
    assert_eq!(gate(&mut runtime, GateWhen::Start, None), Some(0));
    assert_eq!(gate(&mut runtime, GateWhen::End, None), Some(4));

    let put = |runtime: &mut Runtime, statuses: &[&str]| {
        let steps: Vec<_> = statuses
            .iter()
            .enumerate()
            .map(|(at, status)| serde_json::json!({"key": format!("s{at}"), "title": format!("Step {at}"), "status": status}))
            .collect();
        let plan: crate::plans::Plan = serde_json::from_value(serde_json::json!({
            "session": {"device_id": crate::node::TEST_NODE, "agent": "claude", "session_id": native(WORKER)},
            "steps": steps,
            "created_at_unix_ms": 1, "updated_at_unix_ms": 1
        }))
        .unwrap();
        runtime.plans.book.insert(plan.session.clone(), plan);
        runtime.plans.edit += 1;
    };
    // The worker's plan of five steps: the pin stays after its third.
    put(
        &mut runtime,
        &["done", "working", "planned", "planned", "planned"],
    );
    assert_eq!(gate(&mut runtime, GateWhen::End, Some(3)), Some(3));
    assert_eq!(gate(&mut runtime, GateWhen::End, None), Some(5));
    // Its second step dropped: the third step is the second cell.
    put(
        &mut runtime,
        &["done", "dropped", "working", "planned", "planned"],
    );
    assert_eq!(gate(&mut runtime, GateWhen::End, Some(3)), Some(2));
    // A plan shorter than the place: after its last cell.
    put(&mut runtime, &["done", "working"]);
    assert_eq!(gate(&mut runtime, GateWhen::End, Some(3)), Some(2));
    // Every step of it dropped: the Conductor's steps again.
    put(&mut runtime, &["dropped"]);
    assert_eq!(gate(&mut runtime, GateWhen::End, Some(3)), Some(3));
}

/// A node's fix for its sleeping worker is the worker's status cell, and the
/// cell wakes it as the `request` it was before did: once per new cell, so a
/// worker that wakes, does not look and sleeps again is not woken for the
/// same cell, while a newer one wakes it (PRD letters-missions-simplify B8,
/// B12).
#[test]
fn a_workers_new_status_cell_wakes_it_asleep_once() {
    use crate::missions::{FixReason, PendingWake, WakeEvent};
    let mut runtime = mission_runtime();
    let asleep = |runtime: &mut Runtime| {
        runtime
            .snapshot
            .ui_state
            .agent_sleep
            .records
            .insert(WORKER.into(), record(WORKER));
        runtime.letter_wakes.touch();
    };
    let fix = |runtime: &mut Runtime| {
        let mission = &mut runtime.missions.book.missions[0];
        mission.wake_seq += 1;
        let wake = PendingWake {
            seq: mission.wake_seq,
            node: mission.nodes[0].key.clone(),
            pr: Some(7),
            repo: None,
            event: WakeEvent::Fix,
            head: Some("c3".into()),
            to: Some("agent-2".into()),
            reason: None,
            why: Some(FixReason::CiFailed),
            action: None,
            warning: None,
            ci: None,
            line: None,
            key: None,
            since_unix_ms: None,
            notified: false,
            opened_seq: None,
            round: None,
            owed: Vec::new(),
            handed_back: None,
        };
        crate::runtime::missions::push_wake(mission, wake).unwrap();
        runtime.letter_wakes.touch();
    };
    asleep(&mut runtime);
    runtime.drive_letter_wakes();
    assert_eq!(
        phase(&runtime, WORKER),
        Some(SleepPhase::Sleeping),
        "no cell yet"
    );
    fix(&mut runtime);
    assert!(runtime.drive_letter_wakes());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
    // It wakes, does not look, and sleeps again.
    runtime.snapshot.ui_state.agent_sleep.records.remove(WORKER);
    runtime.letter_wakes.touch();
    runtime.drive_letter_wakes();
    asleep(&mut runtime);
    runtime.drive_letter_wakes();
    assert_eq!(
        phase(&runtime, WORKER),
        Some(SleepPhase::Sleeping),
        "the same cell does not wake it again"
    );
    fix(&mut runtime);
    runtime.drive_letter_wakes();
    assert_eq!(
        phase(&runtime, WORKER),
        Some(SleepPhase::Waking),
        "a newer one does"
    );
}

/// A wake a worker's cell started owns its result: a refusal that can pass
/// is asked again, and the third in a row leaves the worker's node a raise
/// its Conductor's cell says (`wake_refused`), so the failure reaches who can
/// act on it; the same cell wakes nothing more.
#[test]
fn a_cell_wake_that_fails_is_tried_again_and_then_raised_to_the_conductor() {
    use crate::missions::{AttentionReason, FixReason, PendingWake, WakeEvent};
    let mut runtime = mission_runtime();
    runtime
        .snapshot
        .ui_state
        .agent_sleep
        .records
        .insert(WORKER.into(), record(WORKER));
    {
        let mission = &mut runtime.missions.book.missions[0];
        mission.wake_seq += 1;
        let wake = PendingWake {
            seq: mission.wake_seq,
            node: mission.nodes[0].key.clone(),
            pr: Some(7),
            repo: None,
            event: WakeEvent::Fix,
            head: Some("c3".into()),
            to: Some("agent-2".into()),
            reason: None,
            why: Some(FixReason::CiFailed),
            action: None,
            warning: None,
            ci: None,
            line: None,
            key: None,
            since_unix_ms: None,
            notified: false,
            opened_seq: None,
            round: None,
            owed: Vec::new(),
            handed_back: None,
        };
        crate::runtime::missions::push_wake(mission, wake).unwrap();
    }
    runtime.letter_wakes.touch();
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
    for wake in 1..=2 {
        runtime.ingest_agent_wake(WORKER, WakeMode::Resume, refused_wake());
        runtime.drive_letter_wakes();
        runtime.letter_wake_retries_due();
        runtime.drive_letter_wakes();
        assert_eq!(
            phase(&runtime, WORKER),
            Some(SleepPhase::Waking),
            "wake {} starts",
            wake + 1
        );
    }
    runtime.ingest_agent_wake(WORKER, WakeMode::Resume, refused_wake());
    runtime.drive_letter_wakes();
    let node = &runtime.missions.book.missions[0].nodes[0];
    assert_eq!(
        node.attention.as_ref().map(|attention| attention.reason),
        Some(AttentionReason::WakeRefused),
        "the Conductor is told it could not wake the worker"
    );
    runtime.letter_wake_retries_due();
    runtime.letter_wakes.touch();
    runtime.drive_letter_wakes();
    assert_eq!(
        phase(&runtime, WORKER),
        Some(SleepPhase::Failed),
        "the same cell wakes nothing more"
    );
}

fn switch(
    runtime: &mut Runtime,
    id: &str,
    profile: &str,
    check: bool,
) -> Result<serde_json::Value, String> {
    let context = runtime
        .workspace_control_query(crate::node::TEST_NODE, LEAD, Query::Info)
        .unwrap()
        .context;
    let node = crate::node::TEST_NODE;
    if check {
        runtime.agent_switch_check(node, LEAD, &context, id, None, profile)
    } else {
        runtime.agent_switch_command(node, LEAD, &context, id, None, profile)
    }
    .map(|(answer, _)| answer["state"].clone())
}

/// This machine lists one Claude Code profile, `spare`, whose account is
/// `/accounts/spare`, signed in or not as its machine found it, with the
/// variables `env`.
pub(super) fn list_spare_profile(
    runtime: &mut Runtime,
    login: hide_node_link::profiles::ProfileLogin,
    env: &[&str],
) {
    let node = runtime.node.to_string();
    let mut kit = runtime.kit_state(&node);
    kit.profiles = Some(crate::model::ProfilesSnapshot {
        state: crate::model::ProfilesState::Listed,
        version: 1,
        profiles: vec![crate::model::ProfileSnapshot {
            id: "p-spare".to_owned(),
            kind: "claude-code".to_owned(),
            name: "spare".to_owned(),
            account: Some("/accounts/spare".to_owned()),
            program: None,
            env_keys: env.iter().map(|&key| key.to_owned()).collect(),
            empty_env_keys: Vec::new(),
            version: 1,
            install: None,
            folder: None,
            hook: None,
            skill: None,
            login: Some(login),
            wrapper_folder: false,
            program_words: false,
            shares: false,
            startable: true,
            account_key: Some(hide_agent_adapter::AccountKey::Folder(
                "/accounts/spare".to_owned(),
            )),
            account_variables: Vec::new(),
        }],
        defaults: Default::default(),
    });
    runtime.set_kit_state(&node, kit);
}

/// The profile the worker's sleep record wakes on, and whether it is still
/// on its way there from another.
fn wakes_on(runtime: &Runtime) -> (Option<&str>, bool) {
    let record = &runtime.snapshot.ui_state.agent_sleep.records[WORKER];
    (
        record.profile.as_ref().map(|profile| profile.name.as_str()),
        record.moved_from.is_some(),
    )
}

/// The worker at rest beside the lead, with a signed-in `spare` profile.
fn worker_with_spare_profile() -> (Runtime, tempfile::TempDir) {
    let (mut runtime, views) = views(live(session("w-order:t1", Some("idle"))));
    list_spare_profile(
        &mut runtime,
        hide_node_link::profiles::ProfileLogin::SignedIn,
        &[],
    );
    (runtime, views)
}

fn failed_wake(reason: &str) -> WakeOutcome {
    WakeOutcome::Failed {
        reason: reason.to_owned(),
        detail: String::new(),
        passing: false,
    }
}

/// with-hide/hide#3359: `hide agent switch <id> --profile <name>` ends the
/// resting child, on the operator's screen too, and wakes it on the other
/// profile in the same pane with its conversation to carry. Its caller reads
/// `switching` until the conversation is open, then `switched`, and the
/// conversation is kept as a carried one.
#[test]
fn hide_agent_switch_moves_a_resting_agent_to_another_profile_with_its_conversation() {
    let (mut runtime, _views) = worker_with_spare_profile();
    visit(&mut runtime, "w-order:t2");

    assert_eq!(
        switch(&mut runtime, "agent-2", "gone", false).unwrap_err(),
        "profile_gone"
    );
    assert_eq!(
        switch(&mut runtime, "agent-2", "default", false).unwrap(),
        "switched",
        "it runs there"
    );
    assert_eq!(phase(&runtime, WORKER), None);

    assert_eq!(
        switch(&mut runtime, "agent-2", "spare", false).unwrap(),
        "switching"
    );
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
    assert_eq!(wakes_on(&runtime), (Some("spare"), true));
    assert_eq!(
        switch(&mut runtime, "agent-2", "spare", false).unwrap(),
        "switching",
        "asked again, it is the same move"
    );
    assert_eq!(
        switch(&mut runtime, "agent-2", "default", false).unwrap_err(),
        "agent_switch_running"
    );

    runtime.ingest_agent_sleep_end(WORKER, Ok(4));
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
    assert_eq!(
        runtime.snapshot.ui_state.agent_sleep.carried,
        [native(WORKER)]
    );
    runtime.ingest_agent_wake(WORKER, WakeMode::Resume, WakeOutcome::Started);
    assert_eq!(wakes_on(&runtime), (Some("spare"), false));
    assert_eq!(
        switch(&mut runtime, "agent-2", "spare", true).unwrap(),
        "switching",
        "started, and not open yet"
    );
    runtime.end_agent_switch(WORKER, Ok(()));
    assert_eq!(
        switch(&mut runtime, "agent-2", "spare", true).unwrap(),
        "switched"
    );
}

/// with-hide/hide#3359: a move that fails before anything starts on the other
/// profile is taken back, the agent waking again where it was, so its next
/// wake does not fail the same way; one whose start failed there stays, and
/// goes back when it is asked to.
#[test]
fn a_switch_that_could_not_carry_the_conversation_wakes_the_agent_where_it_was() {
    use crate::agent_sleep_engine::{WAKE_DIVERGED, WAKE_NOT_CARRIED, WAKE_NOT_RESUMED};
    let (mut runtime, _views) = worker_with_spare_profile();
    switch(&mut runtime, "agent-2", "spare", false).unwrap();
    runtime.ingest_agent_sleep_end(WORKER, Ok(4));
    for (reason, code) in [
        (WAKE_DIVERGED, "agent_switch_diverged"),
        (WAKE_NOT_CARRIED, "agent_switch_not_copied"),
        ("profile_refused", "profile_refused"),
    ] {
        runtime.ingest_agent_wake(WORKER, WakeMode::Resume, failed_wake(reason));
        assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking), "{code}");
        assert_eq!(wakes_on(&runtime), (None, false), "{code}");
        assert_eq!(
            switch(&mut runtime, "agent-2", "spare", true).unwrap_err(),
            code
        );
        assert_eq!(
            switch(&mut runtime, "agent-2", "spare", true).unwrap_err(),
            "agent_switch_not_started",
            "told once"
        );
        // It did not wake there either, and is moved again from its sleep.
        runtime.ingest_agent_wake(WORKER, WakeMode::Resume, failed_wake(WAKE_NOT_RESUMED));
        assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Failed), "{code}");
        assert_eq!(
            switch(&mut runtime, "agent-2", "spare", false).unwrap(),
            "switching"
        );
    }
    runtime.ingest_agent_wake(WORKER, WakeMode::Resume, failed_wake(WAKE_NOT_RESUMED));
    assert_eq!(
        switch(&mut runtime, "agent-2", "spare", true).unwrap_err(),
        "agent_switch_not_resumed"
    );
    assert_eq!(wakes_on(&runtime), (Some("spare"), true));
    switch(&mut runtime, "agent-2", "default", false).unwrap();
    assert_eq!(wakes_on(&runtime), (None, false));
}

/// with-hide/hide#3359: an agent that was not ended for its switch runs on
/// where it was, and its caller hears why; an end nobody could read is no
/// answer yet, and the pane's next session finishes the switch or says that
/// the agent runs on.
#[test]
fn a_switch_whose_agent_was_not_ended_says_why_and_an_unread_end_goes_on() {
    for (error, code) in [
        (EndError::Busy(String::new()), "agent_switch_working"),
        (EndError::Unsent(String::new()), "agent_switch_unsent_text"),
        (EndError::Failed(String::new()), "agent_switch_not_ended"),
    ] {
        let (mut runtime, _views) = worker_with_spare_profile();
        switch(&mut runtime, "agent-2", "spare", false).unwrap();
        runtime.ingest_agent_sleep_end(WORKER, Err(error));
        assert_eq!(phase(&runtime, WORKER), None);
        assert_eq!(
            switch(&mut runtime, "agent-2", "spare", true).unwrap_err(),
            code
        );
    }

    let unread = || {
        let (mut runtime, views) = worker_with_spare_profile();
        switch(&mut runtime, "agent-2", "spare", false).unwrap();
        runtime.ingest_agent_sleep_end(WORKER, Err(EndError::Unread(String::new())));
        assert_eq!(
            switch(&mut runtime, "agent-2", "spare", true).unwrap(),
            "switching"
        );
        (runtime, views)
    };
    // The agent is gone from the pane: it had ended.
    let (mut runtime, _views) = unread();
    show(&mut runtime, session("w-order:t1", None));
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
    assert_eq!(wakes_on(&runtime), (Some("spare"), true));
    // It is still there: it runs on.
    let (mut runtime, _views) = unread();
    show(&mut runtime, session("w-order:t1", Some("idle")));
    assert_eq!(phase(&runtime, WORKER), None);
    assert_eq!(
        switch(&mut runtime, "agent-2", "spare", true).unwrap_err(),
        "agent_switch_not_ended"
    );
}

/// The worker stopped at its account's usage limit, with one other account,
/// `spare`, and `자동 계정 전환` turned on for its agent once `on`.
fn worker_at_its_limit(on: bool) -> (Runtime, tempfile::TempDir, SessionSnapshotPayload) {
    use hide_agent_adapter::definition::Asks;
    let mut shown = session("w-order:t1", Some("blocked"));
    worker_in(&mut shown).screen_asks = Some(Asks::UsageLimit);
    let (mut runtime, views) = views(live(shown.clone()));
    list_spare_profile(
        &mut runtime,
        hide_node_link::profiles::ProfileLogin::SignedIn,
        &[],
    );
    show(&mut runtime, shown.clone());
    if on {
        let on = serde_json::json!({"op": "enable", "agent": "claude-code", "enabled": true});
        assert!(runtime.set_auto_switch(serde_json::from_value(on).unwrap()));
    }
    (runtime, views, shown)
}

fn worker_in(shown: &mut SessionSnapshotPayload) -> &mut crate::sidebar::SessionAgentPayload {
    shown
        .agents
        .iter_mut()
        .find(|agent| agent.pane_id.as_deref() == Some(WORKER))
        .unwrap()
}

/// What the worker's row says: its demand and activity, the account it moves
/// to, why the last move did not happen, and whether every account is spent.
fn limit_row(runtime: &Runtime) -> (String, String, Option<String>, Option<String>, bool) {
    let row = runtime.agent_row(WORKER).unwrap();
    let stop = row.limit_stop.clone().unwrap_or_default();
    (
        row.demand.clone(),
        row.activity.clone(),
        stop.moving.and_then(|moving| moving.to),
        stop.failed.map(|failed| failed.code),
        stop.spent,
    )
}

fn stopped(
    failed: Option<&str>,
    spent: bool,
) -> (String, String, Option<String>, Option<String>, bool) {
    let failed = failed.map(str::to_owned);
    ("error".into(), "stopped".into(), None, failed, spent)
}

fn moving() -> (String, String, Option<String>, Option<String>, bool) {
    let to = Some("spare".to_owned());
    ("none".into(), "working".into(), to, None, false)
}

/// `자동 계정 전환`: with it on, an agent its usage limit stopped goes on in the
/// next account by itself, its row reading as at work from the first look, so
/// nobody hears of a stop. The next account refusing it too is passed over:
/// with none left it stands at its limit and says that every account is, until
/// a turn of it finishes.
#[test]
fn an_agent_at_its_limit_goes_on_in_the_next_account_by_itself_once_each() {
    let (mut runtime, _views, mut shown) = worker_at_its_limit(false);
    let set = |runtime: &mut Runtime, change: serde_json::Value| {
        assert!(runtime.set_auto_switch(serde_json::from_value(change).unwrap()));
    };
    assert_eq!(limit_row(&runtime), stopped(None, false), "off at first");
    assert!(!runtime.drive_auto_switches());

    let skip = |skipped: bool| serde_json::json!({"op": "skip", "agent": "claude-code", "profile": "p-spare", "skipped": skipped});
    set(&mut runtime, skip(true));
    let on = serde_json::json!({"op": "enable", "agent": "claude-code", "enabled": true});
    set(&mut runtime, on);
    assert_eq!(limit_row(&runtime), stopped(None, false), "it is kept out");
    assert!(!runtime.drive_auto_switches());

    set(&mut runtime, skip(false));
    assert_eq!(limit_row(&runtime), moving(), "before the move begins");
    assert_eq!(phase(&runtime, WORKER), None);
    assert!(runtime.drive_auto_switches());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
    assert_eq!(limit_row(&runtime), moving());
    runtime.ingest_agent_sleep_end(WORKER, Ok(4));
    assert_eq!(wakes_on(&runtime), (Some("spare"), true));
    assert_eq!(limit_row(&runtime), moving());
    let sleeps = &runtime.snapshot.ui_state.agent_sleep;
    assert!(
        !sleeps.continued_to(true, "claude", "p-spare"),
        "the operator did not pick it"
    );
    runtime.ingest_agent_wake(WORKER, WakeMode::Resume, WakeOutcome::Started);
    runtime.end_agent_switch(WORKER, Ok(()));
    assert!(runtime.input_queue_panes().contains(WORKER));

    // The next account refuses it too: the woken agent, seen anew.
    worker_in(&mut shown).state_change_seq = Some(9);
    show(&mut runtime, shown);
    runtime.drive_auto_switches();
    assert_eq!(limit_row(&runtime), stopped(None, true));
    assert!(!runtime.drive_auto_switches(), "it goes round no more");

    // A turn that finished before it was told to go on is not one of the new
    // account's; one after it is, and every account counts again.
    for (number, kept) in [(1, true), (u64::MAX, false)] {
        let agents = &mut runtime.snapshot.navigator.agents;
        let row = agents.iter_mut().find(|row| row.pane_id == WORKER).unwrap();
        row.at_limit = false;
        row.limit_stop = None;
        row.turn.phase = crate::model::TurnPhase::Resting;
        row.turn.ended = Some(crate::model::TurnEnd::Done);
        row.turn.number = number;
        runtime.drive_auto_switches();
        assert_eq!(runtime.auto_switch_tried.contains_key(WORKER), kept);
    }
}

/// A move by itself that does not happen gives the row back what it said,
/// with the reason, and the account it did not reach is not one that refused
/// it. One that stops on the new account says what it stopped on.
#[test]
fn a_move_by_itself_that_fails_leaves_no_row_at_work() {
    use hide_agent_adapter::definition::Asks;
    let (mut runtime, _views, _shown) = worker_at_its_limit(true);
    runtime.drive_auto_switches();
    assert!(runtime.ingest_agent_sleep_end(WORKER, Err(EndError::Unsent(String::new()))));
    let unsent = stopped(Some("agent_switch_unsent_text"), false);
    assert_eq!(limit_row(&runtime), unsent);
    assert!(!runtime.drive_auto_switches(), "it waits for the operator");

    let (mut runtime, _views, mut shown) = worker_at_its_limit(true);
    runtime.drive_auto_switches();
    runtime.ingest_agent_sleep_end(WORKER, Ok(4));
    runtime.ingest_agent_wake(WORKER, WakeMode::Resume, WakeOutcome::Started);
    let worker = worker_in(&mut shown);
    worker.state_change_seq = Some(9);
    worker.screen_asks = Some(Asks::SignIn);
    show(&mut runtime, shown);
    assert_eq!(limit_row(&runtime), moving());
    assert!(runtime.end_agent_switch(WORKER, Err("agent_switch_sign_in")));
    let row = runtime.agent_row(WORKER).unwrap();
    assert_eq!((row.demand.as_str(), row.blocked), ("approval", true));
    assert_ne!(row.activity, "working");
}

/// The children an agent delegated run on in panes of their own, so it moves
/// while they work; a subagent inside its program would end with it, so it
/// waits for that one.
#[test]
fn an_agent_moves_while_its_children_work_and_waits_for_its_own_subagents() {
    for (children, subagents, begun) in [(true, 0, true), (false, 1, false), (false, 0, true)] {
        let (mut runtime, _views, _shown) = worker_at_its_limit(true);
        let agents = &mut runtime.snapshot.navigator.agents;
        let row = agents.iter_mut().find(|row| row.pane_id == WORKER).unwrap();
        row.children_moving = children;
        row.subagents = subagents;
        runtime.drive_auto_switches();
        let ending = begun.then_some(SleepPhase::Ending);
        assert_eq!(phase(&runtime, WORKER), ending, "{children} {subagents}");
        if !begun {
            assert_eq!(limit_row(&runtime), stopped(None, false));
            assert!(runtime.auto_switch_tried.is_empty());
        }
    }
}

/// Once an agent was told to go on in an account, only a stop of a turn begun
/// since is that account's: an older one still on the row moves nothing, and
/// reads as stopped with the button rather than as moving.
#[test]
fn a_stop_from_before_the_go_on_line_moves_nothing() {
    let (mut runtime, _views, _shown) = worker_at_its_limit(true);
    runtime.drive_auto_switches();
    runtime.end_agent_switch(WORKER, Ok(()));
    let mut row = runtime.agent_row(WORKER).unwrap().clone();
    row.at_limit = true;
    for (number, moves) in [(1, false), (u64::MAX, true)] {
        row.turn.number = number;
        let stop = runtime.limit_stop(&row).expect("a limit holds it");
        assert_eq!((stop.moving.is_some(), stop.spent), (moves, false));
        assert_eq!(stop.elsewhere, ["p-spare"]);
    }
}

/// Two profiles in one account are one place to go: kept out by either, a
/// conversation never reaches the account through the other.
#[test]
fn a_kept_out_account_is_kept_out_through_every_profile_of_it() {
    let (mut runtime, _views, _shown) = worker_at_its_limit(false);
    let node = runtime.node.to_string();
    let mut kit = runtime.kit_state(&node);
    let listed = kit.profiles.as_mut().unwrap();
    let mut wrapper = listed.profiles[0].clone();
    wrapper.id = "p-wrapper".to_owned();
    wrapper.name = "wrapper".to_owned();
    listed.profiles.push(wrapper);
    runtime.set_kit_state(&node, kit);
    for change in [
        serde_json::json!({"op": "skip", "agent": "claude-code", "profile": "p-wrapper", "skipped": true}),
        serde_json::json!({"op": "enable", "agent": "claude-code", "enabled": true}),
    ] {
        assert!(runtime.set_auto_switch(serde_json::from_value(change).unwrap()));
    }
    runtime.drive_auto_switches();
    assert_eq!(limit_row(&runtime), stopped(None, false));
    assert_eq!(phase(&runtime, WORKER), None);
}

/// `이어하기` on an agent its account's usage limit stopped: the row offers the
/// other account, a move that did not happen says where to and why on the row
/// at once, with no word from the engine, and leaves the agent where it was,
/// and the next press moves it. The account is known from when the conversation
/// went there, so the window asks no second time. Once it is open there the
/// agent is told to go on.
#[test]
fn continuing_an_agent_at_its_limit_moves_it_or_says_on_its_row_why_not() {
    use hide_agent_adapter::definition::Asks;
    let mut shown = session("w-order:t1", Some("blocked"));
    let worker = shown
        .agents
        .iter_mut()
        .find(|agent| agent.pane_id.as_deref() == Some(WORKER))
        .unwrap();
    worker.screen_asks = Some(Asks::UsageLimit);
    let (mut runtime, _views) = views(live(shown.clone()));
    list_spare_profile(
        &mut runtime,
        hide_node_link::profiles::ProfileLogin::SignedIn,
        &[],
    );
    show(&mut runtime, shown);
    let press = |runtime: &mut Runtime, profile: &str| {
        let payload = serde_json::json!({"pane_id": WORKER, "profile": profile});
        runtime.request_agent_continue(serde_json::from_value(payload).unwrap())
    };
    let stop = |runtime: &Runtime| {
        let row = runtime.agent_row(WORKER).unwrap();
        assert_eq!((row.demand.as_str(), row.blocked), ("error", false));
        let stop = row.limit_stop.clone().expect("the row offers it");
        assert_eq!(stop.current.as_deref(), Some("default"));
        assert_eq!(stop.elsewhere, ["p-spare"]);
        (
            stop.known,
            stop.failed.map(|failed| (failed.to, failed.code)),
        )
    };
    let none: Vec<String> = Vec::new();
    assert_eq!(stop(&runtime), (none.clone(), None));
    // The offer follows the machine's list at once: a profile in the account
    // that is used up is none to go to.
    let node = runtime.node.to_string();
    let mut shared = runtime.kit_state(&node).profiles.unwrap();
    shared.profiles[0].account_key = Some(hide_agent_adapter::AccountKey::Default);
    let mut kit = runtime.kit_state(&node);
    kit.profiles = Some(shared);
    runtime.set_kit_state(&node, kit);
    assert!(runtime.lay_limit_stops(&node));
    let offered = runtime.agent_row(WORKER).unwrap().limit_stop.clone();
    assert_eq!(offered.unwrap().elsewhere, none);
    list_spare_profile(
        &mut runtime,
        hide_node_link::profiles::ProfileLogin::SignedIn,
        &[],
    );
    assert!(runtime.lay_limit_stops(&node));

    assert!(press(&mut runtime, "p-gone"));
    assert_eq!(
        stop(&runtime),
        (none.clone(), Some((None, "profile_gone".into())))
    );
    use hide_node_link::profiles::ProfileLogin::{SignedIn, SignedOut};
    list_spare_profile(&mut runtime, SignedOut, &[]);
    assert!(press(&mut runtime, "p-spare"));
    let signed_out = (Some("spare".into()), "profile_signed_out".into());
    assert_eq!(stop(&runtime), (none.clone(), Some(signed_out)));
    list_spare_profile(&mut runtime, SignedIn, &[]);
    assert_eq!(phase(&runtime, WORKER), None);

    assert!(press(&mut runtime, "p-spare"));
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
    assert!(!press(&mut runtime, "default"), "one move at a time");
    assert!(runtime.ingest_agent_sleep_end(WORKER, Err(EndError::Unsent(String::new()))));
    let unsent = (Some("spare".into()), "agent_switch_unsent_text".into());
    assert_eq!(stop(&runtime), (none, Some(unsent)));

    press(&mut runtime, "p-spare");
    runtime.ingest_agent_sleep_end(WORKER, Ok(4));
    assert_eq!(wakes_on(&runtime), (Some("spare"), true));
    let sleeps = &runtime.snapshot.ui_state.agent_sleep;
    assert!(sleeps.continued_to(true, "claude", "p-spare"));
    runtime.ingest_agent_wake(WORKER, WakeMode::Resume, WakeOutcome::Started);
    runtime.end_agent_switch(WORKER, Ok(()));
    assert!(
        runtime.input_queue_panes().contains(WORKER),
        "told to go on"
    );
}

/// The worker at its limit with `이어하기` pressed for the agent Codex.
fn worker_handed_to_codex() -> (Runtime, tempfile::TempDir, SessionSnapshotPayload) {
    let (mut runtime, views, shown) = worker_at_its_limit(false);
    let mine = "and mine".to_owned();
    let queued = runtime.queue_input(WORKER, mine, Vec::new(), 0, String::new());
    queued.expect("the operator's own words wait for the agent");
    let payload = serde_json::json!({"pane_id": WORKER, "profile": "default", "agent": "codex"});
    assert!(runtime.request_agent_continue(serde_json::from_value(payload).unwrap()));
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending));
    (runtime, views, shown)
}

/// Codex shows in the worker's pane, before its first turn names a session.
fn codex_starts(shown: &mut SessionSnapshotPayload) {
    let worker = worker_in(shown);
    worker.agent = Some("codex".into());
    worker.state_change_seq = Some(9);
    worker.agent_session = None;
    worker.lineage_session = None;
    worker.screen_asks = None;
}

/// The worker's pane as its shell alone, its agent having ended.
fn exited(shown: &mut SessionSnapshotPayload) {
    let other = |pane: Option<&str>| pane != Some(WORKER);
    shown.agents.retain(|agent| other(agent.pane_id.as_deref()));
    let panes = shown.panes.iter_mut();
    for pane in panes.filter(|pane| pane.pane_id == WORKER) {
        pane.no_agent = Some(crate::session_sync::NoAgent::Exited);
    }
}

/// An agent whose sleep closes its pane (Pi, omp, Grok) moves in that pane as
/// any other does, to another account of its own or its work to another
/// agent: the pane never closes, and it wakes there with its conversation.
#[test]
fn an_agent_whose_sleep_closes_its_pane_moves_in_that_pane() {
    for kind in ["pi", "omp", "grok"] {
        for (profile, other) in [("p-spare", None), ("default", Some("codex"))] {
            let (mut runtime, _views, mut shown) = worker_at_its_limit(false);
            let node = runtime.node.to_string();
            let mut kit = runtime.kit_state(&node);
            kind.clone_into(&mut kit.profiles.as_mut().unwrap().profiles[0].kind);
            runtime.set_kit_state(&node, kit);
            let worker = worker_in(&mut shown);
            worker.agent = Some(kind.to_owned());
            worker.facts = Some(crate::request_view::RowFacts {
                native_session_id: Some(native(WORKER)),
                ..Default::default()
            });
            show(&mut runtime, shown);
            let press = serde_json::json!({"pane_id": WORKER, "profile": profile, "agent": other});
            assert!(runtime.request_agent_continue(serde_json::from_value(press).unwrap()));
            assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Ending), "{kind}");
            let sleeps = &runtime.snapshot.ui_state.agent_sleep;
            assert!(sleeps.dormant.is_empty(), "{kind}: its pane stays");

            runtime.ingest_agent_sleep_end(WORKER, Ok(4));
            assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking), "{kind}");
            let carried = &runtime.snapshot.ui_state.agent_sleep.carried;
            if other.is_some() {
                assert!(carried.is_empty(), "{kind}: nothing is copied");
            } else {
                assert_eq!(wakes_on(&runtime), (Some("spare"), true), "{kind}");
                assert_eq!(carried, &[native(WORKER)], "{kind}");
            }
        }
    }
}

/// A session file's name in the account folder `account`, as Pi names one.
fn pi_file(account: &str, id: &str) -> String {
    format!("{account}/sessions/--repo--/2026-12-30T05-08-33-883Z_{id}.jsonl")
}

/// Makes registration `id` a Pi's in the conversation file `file`, and has the
/// agent in `pane` of `shown` report the file `now` from the same terminal.
fn pi_reports(
    runtime: &mut Runtime,
    shown: &mut SessionSnapshotPayload,
    (id, pane): (&str, &str),
    file: &str,
    now: &str,
) {
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    let mut records = ledger.agents.iter_mut();
    let record = records.find(|record| record.id == id).unwrap();
    record.session = file.to_owned();
    record.terminal_id = Some("terminal".to_owned());
    record.actor.kind = "pi".to_owned();
    record.actor.session = crate::engine::tokens::session_digest(file);
    runtime.delivery_ledger = Ok(Arc::new(ledger));
    let mut agents = shown.agents.iter_mut();
    let agent = agents
        .find(|agent| agent.pane_id.as_deref() == Some(pane))
        .unwrap();
    agent.agent = Some("pi".to_owned());
    agent.agent_session = Some(crate::sidebar::SessionAgentSessionPayload {
        kind: "path".to_owned(),
        value: now.to_owned(),
    });
    agent.lineage_session = crate::engine::tokens::session_digest(now);
    for shown in shown.panes.iter_mut().filter(|shown| shown.pane_id == pane) {
        shown.terminal_id = Some("terminal".to_owned());
    }
}

/// Pi and omp name their conversation by its file, which has another path in
/// the account it was carried to: the agent's registration goes on with it, and
/// another conversation in the pane is another agent's as ever.
#[test]
fn a_registration_follows_its_conversation_into_the_other_accounts_folder() {
    let digest = |path: &str| crate::engine::tokens::session_digest(path);
    let here = pi_file("/accounts/own", "one");
    for (id, follows) in [("one", true), ("two", false)] {
        let now = pi_file("/accounts/work", id);
        let (mut runtime, _views, mut shown) = worker_at_its_limit(false);
        pi_reports(&mut runtime, &mut shown, ("agent-2", WORKER), &here, &now);
        show(&mut runtime, shown);

        let rebinds = runtime.delivery_registration_rebinds();
        assert_eq!(rebinds.contains_key("agent-2"), follows, "{now}");
        assert!(!follows || runtime.delivery_successions().is_empty());
        let mut ledger = (*runtime.delivery_state().unwrap()).clone();
        crate::coordination::rebind(&mut ledger, &rebinds);
        let mut records = ledger.agents.iter();
        let record = records.find(|record| record.id == "agent-2").unwrap();
        let session = if follows { &now } else { &here };
        assert_eq!(
            (&record.session, &record.actor.session),
            (session, &digest(session))
        );
    }
}

/// A child that sleeps while its Pi parent moves to another account stays that
/// parent's child.
#[test]
fn a_sleeping_child_stays_its_parents_when_the_parent_moves_accounts() {
    let digest = |path: &str| crate::engine::tokens::session_digest(path);
    let here = pi_file("/accounts/own", "one");
    let now = pi_file("/accounts/work", "one");
    let mut shown = session("w-order:t1", None);
    let mut runtime = live(shown.clone());
    let mut asleep = record(WORKER);
    asleep.parent_session = digest(&here);
    let records = &mut runtime.snapshot.ui_state.agent_sleep.records;
    records.insert(WORKER.into(), asleep);
    pi_reports(&mut runtime, &mut shown, ("agent-1", LEAD), &here, &now);
    show(&mut runtime, shown);
    assert_eq!(
        runtime.snapshot.ui_state.agent_sleep.records[WORKER].parent_session,
        digest(&now)
    );
}

/// The line that waits first in the worker's pane, and whether it is the first
/// of the agent that takes its work over.
fn first_words(runtime: &Runtime) -> (String, bool) {
    let queues = &runtime.input_queue.queues;
    let line = queues.line(WORKER, None).expect("a line waits");
    (line.text.clone(), queues.taking_over(WORKER).is_some())
}

/// The other agent the worker's row says its work moves to, and the one it
/// did not reach with why not.
fn handed(runtime: &Runtime) -> (Option<String>, Option<(String, String)>) {
    let stop = runtime.agent_row(WORKER).unwrap().limit_stop.clone();
    let stop = stop.unwrap_or_default();
    (
        stop.moving.and_then(|moving| moving.agent),
        stop.failed
            .and_then(|failed| Some((failed.agent?, failed.code))),
    )
}

/// `이어하기` in another agent: the stopped one ends as for a move, the other
/// starts new in its pane, and its first line says where the conversation is
/// read, waiting behind whatever the other's start asks and before the words
/// the operator left for the one that stopped, which wait for them. Its record
/// stays the stopped agent's until the pane shows the other, and going there
/// again asks nothing.
#[test]
fn an_agent_at_its_limit_hands_its_work_to_another_agent_in_its_pane() {
    use hide_agent_adapter::definition::Asks;
    let (mut runtime, _views, mut shown) = worker_handed_to_codex();
    assert_eq!(handed(&runtime), (Some("codex".into()), None));
    assert_eq!(runtime.agent_row(WORKER).unwrap().activity, "working");
    let records = &mut runtime.snapshot.ui_state.agent_sleep.records;
    records.get_mut(WORKER).unwrap().identity_label = "Fix the retry".to_owned();
    runtime.ingest_agent_sleep_end(WORKER, Ok(4));
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
    assert_eq!(handed(&runtime), (Some("codex".into()), None));
    let sleeps = &runtime.snapshot.ui_state.agent_sleep;
    let record = &sleeps.records[WORKER];
    assert_eq!(record.kind, "claude");
    assert_eq!(record.session_id.as_deref(), Some(native(WORKER).as_str()));
    assert!(sleeps.carried.is_empty(), "nothing is copied");
    assert_eq!(sleeps.continued_agents(true, "claude"), ["codex/default"]);
    assert!(sleeps.continued_agents(true, "codex").is_empty());
    assert!(sleeps.continued_agents(false, "claude").is_empty());
    assert_eq!(
        runtime.snapshot.ui_state.pane_launches[WORKER].kind,
        "codex"
    );

    runtime.ingest_agent_wake(WORKER, WakeMode::Fresh, WakeOutcome::Started);
    assert_eq!(first_words(&runtime), ("and mine".into(), false));
    assert!(runtime.taker_asks(WORKER));
    let (first, taking_over) = first_words(&runtime);
    assert!(taking_over);
    let read = format!("hide session show {}", native(WORKER));
    assert!(first.contains(&read), "{first}");
    assert!(first.contains("Claude Code: Fix the retry\n"), "{first}");

    // Neither a read from before the other started nor the other itself, at a
    // question of its start, costs it the line.
    runtime.send_queued_lines(unix_milliseconds());
    assert_eq!(first_words(&runtime), (first.clone(), true));
    codex_starts(&mut shown);
    worker_in(&mut shown).screen_asks = Some(Asks::FolderTrust);
    show(&mut runtime, shown);
    assert_eq!(phase(&runtime, WORKER), None);
    assert_eq!(handed(&runtime), (None, None), "its row asks for itself");
    assert_eq!(runtime.agent_row(WORKER).unwrap().demand, "approval");
    runtime.send_queued_lines(unix_milliseconds());
    assert_eq!(first_words(&runtime), (first, true));
    runtime.agent_switch_opened(WORKER, Opened::Open);
    assert!(!runtime.agent_switch_runs(WORKER));
    let queue = &runtime.input_queue.queues.panes[WORKER];
    assert_eq!((queue.lines.len(), queue.paused), (2, true));
}

/// Work that did not reach the other agent goes on being the stopped one's:
/// it wakes again on its conversation, with the reason on its row, whether the
/// other could not be started or ended before it took a word. A start that may
/// have been typed is followed by none.
#[test]
fn an_agent_another_did_not_take_over_from_wakes_on_its_conversation_again() {
    use crate::agent_sleep_engine::{WAKE_NOT_READY, WAKE_NOT_STARTED};
    let not_opened = |code: &str| (None, Some(("codex".to_owned(), code.to_owned())));
    for (reason, code, wakes) in [
        (WAKE_NOT_STARTED, "agent_switch_not_opened", true),
        ("profile_refused", "profile_refused", true),
        (WAKE_NOT_READY, "agent_switch_not_opened", false),
    ] {
        let (mut runtime, _views, _shown) = worker_handed_to_codex();
        runtime.ingest_agent_sleep_end(WORKER, Ok(4));
        runtime.ingest_agent_wake(WORKER, WakeMode::Fresh, failed_wake(reason));
        let now = match wakes {
            true => SleepPhase::Waking,
            false => SleepPhase::Failed,
        };
        assert_eq!(phase(&runtime, WORKER), Some(now), "{reason}");
        assert_eq!(handed(&runtime), not_opened(code), "{reason}");
        let launched = runtime.snapshot.ui_state.pane_launches.get(WORKER);
        let kind = if wakes { "claude" } else { "codex" };
        assert_eq!(launched.unwrap().kind, kind, "{reason}");
    }

    // It ended at once, or was ended at the question of its start.
    for asked in [false, true] {
        let (mut runtime, _views, mut shown) = worker_handed_to_codex();
        runtime.ingest_agent_sleep_end(WORKER, Ok(4));
        runtime.ingest_agent_wake(WORKER, WakeMode::Fresh, WakeOutcome::Started);
        codex_starts(&mut shown);
        show(&mut runtime, shown.clone());
        assert_eq!(phase(&runtime, WORKER), None, "the pane shows it");
        assert!(!asked || runtime.taker_asks(WORKER));
        // The pane's line is looked at with the other agent in the pane.
        runtime.send_queued_lines(unix_milliseconds());
        exited(&mut shown);
        show(&mut runtime, shown.clone());
        runtime.send_queued_lines(unix_milliseconds());
        let gone = runtime.delivery_registrations_gone();
        assert!(!gone.contains_key("agent-2"), "it may come back: {asked}");
        assert!(runtime.agent_switch_opened(WORKER, Opened::Ended));
        assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking), "{asked}");
        let record = &runtime.snapshot.ui_state.agent_sleep.records[WORKER];
        assert_eq!(record.session_id.as_deref(), Some(native(WORKER).as_str()));
        show(&mut runtime, shown);
        let gone = runtime.delivery_registrations_gone();
        assert!(!gone.contains_key("agent-2"), "it comes back: {asked}");
        assert_eq!(handed(&runtime), not_opened("agent_switch_not_opened"));
        assert_eq!(first_words(&runtime), ("and mine".into(), false));
    }
    let (mut runtime, _views, mut shown) = worker_at_its_limit(false);
    exited(&mut shown);
    show(&mut runtime, shown);
    let gone = runtime.delivery_registrations_gone();
    assert!(gone.contains_key("agent-2"), "any other agent's end is one");
}

/// An agent whose conversation Hide cannot carry has no other account to go
/// to, by a press or by itself, and still has the other agents.
#[test]
fn an_agent_whose_conversation_cannot_be_carried_has_the_other_agents_alone() {
    let (mut runtime, _views, _shown) = worker_at_its_limit(true);
    let on = serde_json::json!({"op": "enable", "agent": "antigravity", "enabled": true});
    runtime.set_auto_switch(serde_json::from_value(on).unwrap());
    let mut row = runtime.agent_row(WORKER).unwrap().clone();
    row.agent_kind = "agy".into();
    let stop = runtime.limit_stop(&row).expect("its limit holds it");
    assert!(stop.elsewhere.is_empty() && stop.moving.is_none() && !stop.spent);
}

/// with-hide/hide#3359: a switch refuses before it ends anything: an agent at
/// work, one that asks the operator, and a profile nothing can go on in. An
/// agent its account's usage limit stopped is the one a switch exists for,
/// though its screen reads as waiting for the operator, and a profile that
/// signs in by a variable is not signed out.
#[test]
fn hide_agent_switch_takes_an_agent_at_its_limit_and_no_other_that_is_busy() {
    use hide_agent_adapter::definition::Asks;
    use hide_node_link::profiles::ProfileLogin::{SignedIn, SignedOut};
    let answer = |status: &str, asks: Option<Asks>, login, env: &[&str]| {
        let mut shown = session("w-order:t1", Some(status));
        let worker = shown
            .agents
            .iter_mut()
            .find(|agent| agent.pane_id.as_deref() == Some(WORKER))
            .unwrap();
        worker.screen_asks = asks;
        let (mut runtime, _views) = views(live(shown));
        list_spare_profile(&mut runtime, login, env);
        let answer = switch(&mut runtime, "agent-2", "spare", false);
        (answer, phase(&runtime, WORKER))
    };
    for (status, login, code) in [
        ("working", SignedIn, "agent_switch_working"),
        ("blocked", SignedIn, "agent_switch_waiting_for_you"),
        ("idle", SignedOut, "profile_signed_out"),
    ] {
        assert_eq!(
            answer(status, None, login, &[]),
            (Err(code.to_owned()), None)
        );
    }
    let begun = (Ok("switching".into()), Some(SleepPhase::Ending));
    assert_eq!(
        answer("blocked", Some(Asks::UsageLimit), SignedIn, &[]),
        begun
    );
    assert_eq!(
        answer("idle", None, SignedOut, &["ANTHROPIC_API_KEY"]),
        begun
    );
}

//! A letter from the agent its recipient waits on
//! (docs/delivery/letters-while-working.md): whatever its kind, it rings at
//! rest over the recipient's own question or plan approval, wakes the
//! recipient asleep, keeps it awake and drops its report's sleep, and is
//! taken as the answer. The recipient waits on its sender when it is the
//! sender's delegated child and its turn asks (the incident of mission-142,
//! 2026-12-09: a Codex CLI verifier whose turn made a question call and ended
//! with a report, read as asking, held every letter of its Conductor), or
//! when its own `request` or `block` to the sender waits on the answer.

use super::mission_worker_sleep::{
    LEAD, MINUTE, WORKER, actor, edit_letter, letter, letter_from, live, marks, origins, phase,
    registration, session, session_with, show, sleepers,
};
use super::*;
use crate::agent_sleep::{PaneSessions, SleepPhase};
use crate::delivery::doorbell::Hold;
use crate::delivery::ledger::State;
use hide_session::turns::Waiting;

/// Another agent, no parent of the worker.
const OTHER: &str = "w-order:t3:p";

/// The worker's session read says `wait` for its current state.
fn worker_reads(runtime: &mut Runtime, wait: Waiting) {
    runtime
        .delivery_observations
        .get_mut(WORKER)
        .unwrap()
        .reads(wait);
}

/// The doorbell's verdict on letter `id` a minute on, past every quiet
/// period: whether its bell is typed, and whether it answers what its
/// recipient waits on.
fn verdict(runtime: &Runtime, id: &str) -> Result<bool, Hold> {
    let ledger = runtime.delivery_state().unwrap();
    let letter = ledger
        .letters
        .iter()
        .find(|letter| letter.id == id)
        .unwrap();
    runtime
        .delivery_letter_verdict(letter, unix_milliseconds() + MINUTE)
        .map(|(_, answers)| answers)
}

/// Whether a letter waiting for the worker keeps it awake
/// (`agent_sleep::Awake`).
fn kept_awake(runtime: &Runtime) -> bool {
    let worker = runtime
        .snapshot
        .navigator
        .agents
        .iter()
        .find(|agent| agent.pane_id == WORKER)
        .unwrap();
    PaneSessions::letters(&runtime.delivery_state().unwrap(), |actor| {
        runtime.turn_asks(actor)
    })
    .holds(worker)
}

/// A third registration, `agent-3`, no parent of the worker.
fn with_other(runtime: &mut Runtime) {
    let mut ledger = (*runtime.delivery_state().unwrap()).clone();
    ledger.agents.push(registration("agent-3", OTHER, None));
    runtime.publish_delivery(Arc::new(ledger), true);
}

/// Form (a), the incident: a delegated child resting on its own question
/// takes its parent's letter of any kind, which keeps it awake and is
/// belled over the question; on main a progress letter rode the next
/// handover and every other kind was held `awaiting_operator`.
#[test]
fn a_parents_letter_of_any_kind_is_belled_to_a_child_whose_turn_asks() {
    let mut runtime = live(session("w-order:t1", Some("idle")));
    worker_reads(&mut runtime, Waiting::Question);
    assert!(runtime.turn_asks(&actor(WORKER)));
    let progress = letter(&mut runtime, WORKER, "progress");
    assert!(kept_awake(&runtime), "the answer keeps it awake");
    assert_eq!(verdict(&runtime, &progress), Ok(true));
    for kind in ["report", "request", "block"] {
        let id = letter(&mut runtime, WORKER, kind);
        assert_eq!(verdict(&runtime, &id), Ok(true), "{kind}");
    }
}

/// The wait is judged when the bell is, not when the letter was sent: a
/// parent's progress sent before its child's turn read as asking (8 s after
/// its turn ended, in the incident) rides while the child asks nothing and
/// is belled once it asks.
#[test]
fn a_parents_letter_sent_before_its_child_asked_is_belled_once_it_asks() {
    let mut runtime = live(session("w-order:t1", Some("idle")));
    worker_reads(&mut runtime, Waiting::Nothing);
    let progress = letter(&mut runtime, WORKER, "progress");
    assert_eq!(verdict(&runtime, &progress), Err(Hold::Rides));
    assert!(!kept_awake(&runtime));
    worker_reads(&mut runtime, Waiting::Question);
    assert_eq!(verdict(&runtime, &progress), Ok(true));
    assert!(kept_awake(&runtime));
}

/// What stays as it was: a child asking nothing, a prompt on the screen, a
/// writer that is not the child's parent, and a child's progress to its
/// parent; a plan approval of the child's own is answered as its question is.
#[test]
fn a_letter_its_recipient_waits_on_no_answer_of_or_a_menu_holds_stays_as_it_was() {
    let mut runtime = live(session_with(
        &["w-order:t1", "w-order:t2"],
        "w-order:t1",
        "idle",
        Some("idle"),
    ));
    with_other(&mut runtime);
    worker_reads(&mut runtime, Waiting::Question);
    // The parent waits on no answer of its child: the child's progress
    // rides, whatever the child's own turn asks.
    let to_parent = letter_from(&mut runtime, WORKER, LEAD, "progress");
    assert_eq!(
        verdict(&runtime, &to_parent),
        Err(Hold::Rides),
        "the child's progress to its parent"
    );
    worker_reads(&mut runtime, Waiting::Nothing);
    let progress = letter(&mut runtime, WORKER, "progress");
    let request = letter(&mut runtime, WORKER, "request");
    assert_eq!(
        verdict(&runtime, &progress),
        Err(Hold::Rides),
        "asks nothing"
    );
    assert_eq!(verdict(&runtime, &request), Ok(false));

    // A plan approval of its own is an ask its parent answers too; the
    // composer read right before typing keeps a menu from taking the keys
    // (`doorbell`'s `an_answer_over_a_menu_is_held_by_the_composer_read_and_typed_once_the_composer_shows`).
    worker_reads(&mut runtime, Waiting::PlanApproval);
    assert_eq!(verdict(&runtime, &progress), Ok(true), "a plan approval");
    assert_eq!(verdict(&runtime, &request), Ok(true));

    worker_reads(&mut runtime, Waiting::Question);
    let from_other = letter_from(&mut runtime, OTHER, WORKER, "progress");
    let asked_by_other = letter_from(&mut runtime, OTHER, WORKER, "request");
    assert_eq!(
        verdict(&runtime, &from_other),
        Err(Hold::Rides),
        "no parent"
    );
    assert_eq!(
        verdict(&runtime, &asked_by_other),
        Err(Hold::AwaitingOperator)
    );

    show(&mut runtime, session("w-order:t1", Some("blocked")));
    worker_reads(&mut runtime, Waiting::Question);
    assert_eq!(verdict(&runtime, &progress), Err(Hold::Blocked), "a prompt");
    assert_eq!(verdict(&runtime, &request), Err(Hold::Blocked));
}

/// Form (b), awake: the parent's progress after it was given its child's
/// request is that request's answer, ends its wait as a reply would and is
/// belled; on main it rode the next handover.
#[test]
fn a_letter_from_the_agent_a_request_waits_on_answers_it_and_is_belled() {
    let mut runtime = live(session("w-order:t1", Some("idle")));
    worker_reads(&mut runtime, Waiting::Nothing);
    let asked = letter_from(&mut runtime, WORKER, LEAD, "request");
    edit_letter(&mut runtime, &asked, |letter| {
        letter.state = State::Delivered;
        letter.hook_confirmed = Some(true);
    });
    let answer = letter(&mut runtime, WORKER, "progress");
    let ledger = runtime.delivery_state().unwrap();
    let find = |id: &str| {
        ledger
            .letters
            .iter()
            .find(|letter| letter.id == id)
            .unwrap()
    };
    assert!(!find(&asked).waiting_answer, "the request's wait ended");
    assert_eq!(find(&answer).answers.as_deref(), Some(asked.as_str()));
    assert_eq!(verdict(&runtime, &answer), Ok(true));
}

/// Form (b), asleep: the answer to the request a sleeping child waits on
/// wakes it; on main only a request or a block did. A progress letter it
/// waits on no answer of leaves it asleep, as before.
#[test]
fn the_answer_a_sleeping_child_waits_on_wakes_it() {
    let mut runtime = sleepers(&[WORKER]);
    letter(&mut runtime, WORKER, "progress");
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Sleeping));
    let asked = letter_from(&mut runtime, WORKER, LEAD, "request");
    edit_letter(&mut runtime, &asked, |letter| {
        letter.state = State::Delivered;
        letter.hook_confirmed = Some(true);
    });
    letter(&mut runtime, WORKER, "progress");
    assert!(runtime.drive_letter_wakes());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
}

/// A child that reported and then asks its parent is not finished: the
/// parent's answer, of any kind, drops the report's sleep as a request
/// does; a progress letter while it asks nothing leaves the mark.
#[test]
fn a_parents_answer_to_a_reported_child_that_asks_drops_its_report_sleep() {
    let mut runtime = live(session("w-order:t1", Some("idle")));
    worker_reads(&mut runtime, Waiting::Nothing);
    letter_from(&mut runtime, WORKER, LEAD, "report");
    assert_eq!(origins(&runtime), [("agent-2".to_owned(), "report")]);
    letter(&mut runtime, WORKER, "progress");
    assert_eq!(marks(&runtime), ["agent-2"], "it asks nothing");
    worker_reads(&mut runtime, Waiting::Question);
    letter(&mut runtime, WORKER, "progress");
    assert!(marks(&runtime).is_empty());
}

/// The reply `from` writes to letter `id` with `hide letter reply`, as the
/// store keeps it.
fn reply(runtime: &mut Runtime, from: &str, id: &str) -> String {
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

/// A reply answers a wait only when its original waited on one: the
/// parent's reply to its child's report leaves the report's sleep and rings
/// as a reply does, while its reply to the child's request is that
/// request's answer.
#[test]
fn a_reply_is_an_answer_only_to_a_letter_that_waited() {
    let mut runtime = live(session("w-order:t1", Some("idle")));
    worker_reads(&mut runtime, Waiting::Nothing);
    let report = letter_from(&mut runtime, WORKER, LEAD, "report");
    assert_eq!(marks(&runtime), ["agent-2"]);
    let to_report = reply(&mut runtime, LEAD, &report);
    assert_eq!(marks(&runtime), ["agent-2"], "a reply to a report");
    assert_eq!(answers(&runtime, &to_report), None);
    assert_eq!(verdict(&runtime, &to_report), Ok(false));
    taken(&mut runtime, &to_report);

    let asked = letter_from(&mut runtime, WORKER, LEAD, "request");
    let answer = reply(&mut runtime, LEAD, &asked);
    assert_eq!(answers(&runtime, &answer).as_deref(), Some(asked.as_str()));
    assert_eq!(verdict(&runtime, &answer), Ok(true));
}

/// Asleep, a child is woken by the reply to its request, which it waits
/// on, and not by the reply to its report, which it does not.
#[test]
fn a_reply_wakes_a_sleeping_child_only_when_its_letter_waited() {
    let mut runtime = sleepers(&[WORKER]);
    let report = letter_from(&mut runtime, WORKER, LEAD, "report");
    let to_report = reply(&mut runtime, LEAD, &report);
    runtime.drive_letter_wakes();
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Sleeping));
    taken(&mut runtime, &to_report);
    let asked = letter_from(&mut runtime, WORKER, LEAD, "request");
    reply(&mut runtime, LEAD, &asked);
    assert!(runtime.drive_letter_wakes());
    assert_eq!(phase(&runtime, WORKER), Some(SleepPhase::Waking));
}

/// The letter `id` answers, as the store keeps it.
fn answers(runtime: &Runtime, id: &str) -> Option<String> {
    let ledger = runtime.delivery_state().unwrap();
    let letter = ledger
        .letters
        .iter()
        .find(|letter| letter.id == id)
        .unwrap();
    letter.answers.clone()
}

/// Letter `id` was taken in by its recipient: a letter taken in answers
/// nothing its recipient asks after it.
fn taken(runtime: &mut Runtime, id: &str) {
    edit_letter(runtime, id, |letter| {
        letter.state = State::Delivered;
        letter.hook_confirmed = Some(true);
    });
}

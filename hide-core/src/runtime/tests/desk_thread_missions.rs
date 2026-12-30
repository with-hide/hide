//! The operator's answer to a mission a Hide Bot thread records is an item
//! of that thread's conversation (mission-149): written by the core the
//! moment it takes the answer, so it stands in time order among the
//! thread's items, and read by every screen and by `hide thread read` from
//! that one record. It outlives the mission forgetting its delivered answer
//! (`settle_answered`), and a thread whose body is away draws it when the
//! body comes back.

use super::*;
use crate::model::DeskItem;
use serde_json::json;

/// A mission asking `Which base?` of thread `thread`, which records it, as
/// a Conductor decided it; its question's key.
fn asking(runtime: &mut Runtime) -> (u64, u64) {
    for step in [
        json!({"op": "create", "title": "Fix the bug"}),
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "pr"},
        ]}}),
        json!({"op": "start"}),
        json!({"op": "decide", "line": "Which base?", "options": ["main", "release"], "recommend": 1}),
    ] {
        super::missions::command(runtime, "sender", step).unwrap();
    }
    runtime.open_test_desk();
    let thread = runtime.test_thread();
    runtime.test_thread_mission(thread, "mission-1");
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    mission.conductor.actor = crate::delivery::Actor::desk_thread(thread, crate::node::TEST_NODE);
    mission.conductor.agent_id = None;
    runtime.save_missions();
    runtime.snapshot_delta_payload(0);
    let key = runtime
        .missions
        .book
        .get("mission-1")
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .key;
    (thread, key)
}

/// The mission answers a conversation holds: mission, question, answer,
/// option and key.
fn answers(items: &[DeskItem]) -> Vec<(String, String, String, Option<u8>, u64)> {
    items
        .iter()
        .filter_map(|item| match item {
            DeskItem::MissionAnswer {
                mission,
                question,
                answer,
                option,
                key,
                ..
            } => Some((
                mission.clone(),
                question.clone(),
                answer.clone(),
                *option,
                *key,
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn an_answer_to_a_threads_mission_stands_in_its_conversation_where_it_was_given() {
    let fixture = super::missions::conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (thread, key) = asking(&mut runtime);
    let other = runtime.test_new_thread();
    let conversation = runtime.test_conversation_of(thread);
    let id = conversation.next_id();
    conversation.push(DeskItem::User {
        id,
        text: "before".into(),
        at_ms: 1,
        mentions: Vec::new(),
        attachments: Vec::new(),
        author: Default::default(),
        intent: None,
        spoken: false,
        call: None,
    });
    let unread = runtime.test_thread_unread(thread);

    assert_eq!(
        runtime.answer_mission("mission-1", key, Some(1), None, false),
        Ok(true)
    );
    let items = runtime.test_thread_items(thread).expect("loaded");
    assert_eq!(
        answers(&items),
        [(
            "mission-1".to_owned(),
            "Which base?".to_owned(),
            "main".to_owned(),
            Some(1),
            key
        )]
    );
    assert!(
        matches!(items.last(), Some(DeskItem::MissionAnswer { .. })),
        "it stands after what came before it: {items:?}"
    );
    assert!(
        answers(&runtime.test_thread_items(other).expect("loaded")).is_empty(),
        "a thread that records no such mission gets none"
    );
    assert_eq!(
        runtime.test_thread_unread(thread),
        unread,
        "the operator's own answer makes nothing unread"
    );
    // Delivered: the mission forgets the answer, the thread's record keeps it.
    let mission = runtime.missions.book.get_mut("mission-1").unwrap();
    crate::runtime::mission_events::settle_answered(mission, 2);
    runtime.save_missions();
    runtime.snapshot_delta_payload(0);
    assert!(
        runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .answer
            .is_none()
    );
    assert_eq!(
        answers(&runtime.test_thread_items(thread).expect("loaded")).len(),
        1
    );
}

#[test]
fn a_threads_answer_given_while_its_body_is_away_is_drawn_when_it_comes_back() {
    let fixture = super::missions::conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (thread, key) = asking(&mut runtime);
    let body = runtime.test_thread_put_away(thread);

    assert_eq!(
        runtime.answer_mission(
            "mission-1",
            key,
            None,
            Some("release, 오늘 안에".into()),
            false
        ),
        Ok(true)
    );
    assert_eq!(runtime.test_thread_answers_to_draw(thread), 1);

    runtime.test_thread_read_back(body);
    assert_eq!(
        answers(&runtime.test_thread_items(thread).expect("read back")),
        [(
            "mission-1".to_owned(),
            "Which base?".to_owned(),
            "release, 오늘 안에".to_owned(),
            None,
            key
        )]
    );
    assert_eq!(
        runtime.test_thread_answers_to_draw(thread),
        0,
        "drawn once, held no more"
    );
}

/// Review round 1, F1: the body is saved before the index, so a stop between
/// the two leaves the answer both in the body and on the line; the next read
/// draws it once (engineering #11).
#[test]
fn an_answer_a_stop_left_in_the_body_and_on_the_line_is_drawn_once() {
    let fixture = super::missions::conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (thread, key) = asking(&mut runtime);
    let body = runtime.test_thread_put_away(thread);
    assert_eq!(
        runtime.answer_mission("mission-1", key, Some(2), None, false),
        Ok(true)
    );
    let held = runtime.test_thread_answers_held(thread);
    assert_eq!(held.len(), 1);
    runtime.test_thread_read_back(body);
    // What reached the disk: the body holding the answer, an index still
    // holding it to draw.
    let written = runtime.test_thread_put_away(thread);
    runtime.test_thread_hold_answers(thread, held);
    runtime.test_thread_read_back(written);
    assert_eq!(
        answers(&runtime.test_thread_items(thread).expect("read back")).len(),
        1,
        "drawn once"
    );
    assert_eq!(runtime.test_thread_answers_to_draw(thread), 0);
}

/// Review round 1, F3: what the line holds while the body is away is drawn
/// in the order it happened, a session's end and a mission answer either
/// way round.
#[test]
fn held_ends_and_mission_answers_are_drawn_in_the_order_they_happened() {
    for end_first in [true, false] {
        let fixture = super::missions::conducting();
        let mut runtime = fixture.runtime.lock().unwrap();
        let (thread, key) = asking(&mut runtime);
        let body = runtime.test_thread_put_away(thread);
        assert_eq!(
            runtime.answer_mission("mission-1", key, Some(1), None, false),
            Ok(true)
        );
        let answered_at = runtime.test_thread_answers_held(thread)[0].at_ms;
        let ended_at = if end_first {
            answered_at - 1
        } else {
            answered_at + 1
        };
        runtime.test_thread_end_to_draw(thread, ended_at);
        runtime.test_thread_read_back(body);
        let kinds: Vec<&str> = runtime
            .test_thread_items(thread)
            .expect("read back")
            .iter()
            .filter_map(|item| match item {
                DeskItem::SessionEnd { .. } => Some("end"),
                DeskItem::MissionAnswer { .. } => Some("answer"),
                _ => None,
            })
            .collect();
        let expected = if end_first {
            ["end", "answer"]
        } else {
            ["answer", "end"]
        };
        assert_eq!(kinds, expected, "end first: {end_first}");
    }
}

#[test]
fn the_chip_of_a_mission_taken_over_gives_the_thread_neither_its_answer_nor_a_turn() {
    let fixture = super::missions::conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (thread, key) = asking(&mut runtime);
    let actor = runtime.delivery_observations["sender"].actor.clone();
    runtime
        .missions
        .book
        .get_mut("mission-1")
        .unwrap()
        .conductor
        .actor = actor;
    runtime.save_missions();
    assert_eq!(
        runtime.answer_mission("mission-1", key, Some(1), None, false),
        Ok(true)
    );
    runtime.snapshot_delta_payload(0);
    assert!(answers(&runtime.test_thread_items(thread).unwrap()).is_empty());
    assert!(runtime.test_seat_turn().is_none());
    assert_eq!(runtime.mission_answers_due().len(), 1);
}

/// A start asked again from the ledger's record, or read back from Desk's
/// file, names no mission: the queue starts it as its thread's mission's
/// worker all the same, and where the mission starts none now the job fails
/// with the mission's own refusal and nothing runs.
#[test]
fn a_mission_worker_started_again_from_its_record_is_its_missions_again() {
    use crate::coordination::{Command, Mutation, apply, started::tests::register};
    const WORKER: &str = "mission-1:fix";
    let _turn = crate::recover::lock(&crate::coordination::SPAWN_TURN);
    let fixture = super::missions::conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    let (thread, _) = asking(&mut runtime);
    let caller = crate::delivery::Actor::desk_thread(thread, crate::node::TEST_NODE);
    let mut ledger = crate::delivery::ledger::Ledger::default();
    let parent = register(&mut ledger, &caller);
    let command = Command::Spawn {
        pick: None,
        mission: None,
        plan_node: None,
        plan: None,
        parent: Some(parent.clone()),
        machine: None,
        name: "fixer".into(),
        intent: WORKER.into(),
        kind: "claude".into(),
        repo: Some("/checkouts/fixture".into()),
        branch: Some("fix".into()),
        path: None,
        args: Vec::new(),
        launch: Default::default(),
        brief: Some("fix it".into()),
        task: None,
        beside: false,
        group: None,
        profile: None,
    };
    apply(
        &mut ledger,
        &caller,
        &Mutation::Reserve { parent, command },
        1,
    )
    .unwrap();
    let record = ledger.spawns[0].clone();
    runtime.delivery_ledger = Ok(std::sync::Arc::new(ledger));
    runtime.test_thread_started(thread, None, WORKER);

    let Command::Spawn { mission, .. } = runtime
        .test_admitted_start(thread, record.command())
        .unwrap()
    else {
        unreachable!()
    };
    let mission = mission.expect("its thread's mission");
    assert_eq!(mission.mission, "mission-1");
    assert!(mission.node_worker);

    runtime.missions.book.get_mut("mission-1").unwrap().status =
        crate::missions::MissionStatus::Planning;
    runtime.dispatch_json(&explorer_event("desk_job_requeue", json!({"id": WORKER})));
    let queue = &runtime.test_desk_stored().queue;
    assert_eq!(
        queue
            .iter()
            .map(|job| (job.state, job.code.as_deref()))
            .collect::<Vec<_>>(),
        [(
            crate::desk::QueuedState::Failed,
            Some("mission_not_started")
        )]
    );
    let card = runtime.snapshot.desk_jobs.as_ref().unwrap().jobs[0].clone();
    assert_eq!(card.state, crate::model::DeskJobState::Failed);
}

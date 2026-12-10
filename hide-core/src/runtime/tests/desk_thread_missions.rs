//! A Hide Bot thread keeps the operator's answer to the missions it records
//! (with-hide/hide#3802, verify round 1 F1): a mission forgets its answer
//! once that answer reached the Conductor (`settle_answered`), and the
//! thread's `나 · 미션에 답함` must not go with it.

use super::*;
use serde_json::json;

#[test]
fn a_threads_answer_to_its_mission_stays_once_the_mission_delivered_and_forgot_it() {
    let fixture = super::missions::conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    for step in [
        json!({"op": "create", "title": "Fix the bug"}),
        json!({"op": "plan", "plan": {"nodes": [
            {"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "pr"},
        ]}}),
        json!({"op": "start"}),
        json!({"op": "decide", "line": "Which base?", "options": ["main", "release"], "recommend": 1}),
    ] {
        super::missions::command(&mut runtime, "sender", step).unwrap();
    }
    runtime.open_test_desk();
    let thread = runtime.test_thread();
    let other = runtime.test_new_thread();
    runtime.test_thread_mission(thread, "mission-1");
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
    assert_eq!(
        runtime.answer_mission("mission-1", key, Some(1), None, false),
        Ok(true)
    );

    // Delivered: the mission settles the question and forgets the answer.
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

    let answers = |runtime: &Runtime, number: u64| {
        let section = runtime.snapshot.desk_threads.as_deref().expect("threads");
        section
            .rows
            .iter()
            .chain(&section.live_rows)
            .find(|row| row.number == number)
            .map(|row| {
                row.mission_answers
                    .iter()
                    .map(|one| (one.mission.clone(), one.text.clone()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    assert_eq!(
        answers(&runtime, thread),
        [("mission-1".to_owned(), "main".to_owned())]
    );
    assert!(
        answers(&runtime, other).is_empty(),
        "a thread that records no such mission keeps none"
    );
}

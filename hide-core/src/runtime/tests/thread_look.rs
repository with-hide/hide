//! A pane in front and a Hide Bot thread open at a room's right are read by
//! one look (`look.rs`, `docs/status-model.md`, Hide owns the read axis).

use super::read_on_look::{T1, T2, local_two_tabs, two_finished_tabs};
use super::remote_views::{event, row};
use super::*;

/// One selection moves both: neither is read at a value it passes through,
/// both when it completes. While both stay looked at, their next news is read
/// as it arrives; once the look leaves both, it is news.
#[test]
fn a_pane_in_front_and_an_open_thread_are_read_by_one_look() {
    let path = "/private/tmp/hide-thread-look";
    let mut runtime = two_finished_tabs(path);
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    runtime.test_thread_reply(thread, 2);
    let pane_unread = |runtime: &Runtime| row(runtime, T1).0;
    assert!(pane_unread(&runtime) && runtime.test_thread_unread(thread));

    runtime.change_look(|runtime| {
        runtime.set_operator_focus(Some(T1.to_owned()));
        runtime.set_shown_threads(vec![thread]);
        assert!(pane_unread(runtime) && runtime.test_thread_unread(thread));
    });
    assert!(!pane_unread(&runtime) && !runtime.test_thread_unread(thread));

    runtime.ingest_session(Ok(local_two_tabs(path, [2, 1])));
    runtime.test_thread_reply(thread, 4);
    assert!(!pane_unread(&runtime) && !runtime.test_thread_unread(thread));

    runtime.change_look(|runtime| {
        runtime.set_operator_focus(None);
        runtime.set_shown_threads(Vec::new());
    });
    runtime.ingest_session(Ok(local_two_tabs(path, [3, 1])));
    runtime.test_thread_reply(thread, 6);
    assert!(pane_unread(&runtime) && runtime.test_thread_unread(thread));
}

/// A look reads what it names alone: an open thread reads no pane, and a
/// pane chosen, or an agent a phone has open, reads no thread.
#[test]
fn a_look_reads_only_what_it_names() {
    let mut runtime = two_finished_tabs("/private/tmp/hide-thread-look-alone");
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    runtime.test_thread_reply(thread, 2);

    runtime.set_shown_threads(vec![thread]);
    assert!(row(&runtime, T1).0 && !runtime.test_thread_unread(thread));

    runtime.set_shown_threads(Vec::new());
    runtime.test_thread_reply(thread, 4);
    runtime.set_operator_focus(Some(T1.to_owned()));
    runtime.dispatch_json(&event(
        "phone_viewing",
        serde_json::json!({"pane_ids": [T2]}),
    ));
    assert!(!row(&runtime, T1).0 && !row(&runtime, T2).0);
    assert!(runtime.test_thread_unread(thread));
}

/// A thread a phone has open is read as an agent it has open is: through its
/// last reply as it opens and as each lands, until the phone leaves it.
#[test]
fn a_thread_a_phone_has_open_is_read_until_it_leaves() {
    let mut runtime = runtime();
    runtime.start_test_desk();
    let thread = runtime.test_thread();
    runtime.test_thread_reply(thread, 2);
    let phones = |runtime: &mut Runtime, threads: &[u64]| {
        runtime.dispatch_json(&event(
            "phone_viewing",
            serde_json::json!({"pane_ids": [], "threads": threads}),
        ));
    };
    phones(&mut runtime, &[thread]);
    assert!(!runtime.test_thread_unread(thread));
    runtime.test_thread_reply(thread, 4);
    assert!(!runtime.test_thread_unread(thread));
    phones(&mut runtime, &[]);
    runtime.test_thread_reply(thread, 6);
    assert!(runtime.test_thread_unread(thread));
}

#[test]
fn looking_at_a_thread_never_reads_a_former_handoff_or_its_delegated_pane() {
    use crate::coordination::started::tests::{Child, register, spawn};
    let mut runtime = runtime();
    let _dirs = hold_dirs(&mut runtime);
    runtime.start_test_desk();
    let thread = runtime.test_new_thread();
    let node = runtime.node.as_str().to_owned();
    let mut ledger = crate::delivery::ledger::Ledger::default();
    let actor = crate::delivery::Actor::desk_thread(thread, &node);
    let origin = register(&mut ledger, &actor);
    for (pane, delegated) in [("kept", true), ("conductor", false)] {
        let at = Child {
            machine: &node,
            pane,
            session: pane,
        };
        spawn(&mut ledger, &actor, &origin, delegated, None, pane, at).unwrap();
    }
    let ledger = std::sync::Arc::new(ledger);
    runtime.hide_started = crate::coordination::started::hide_started(&ledger);
    runtime.delivery_ledger = Ok(ledger);
    // Both finished at `seq`, as a pass lays their owner and reads them.
    let finished = |runtime: &mut Runtime, seq: u64| {
        let mut agents = project_agents(
            serde_json::from_value(serde_json::json!({"agents": [
                {"pane_id": "kept", "agent": "claude", "agent_status": "done", "state_change_seq": seq},
                {"pane_id": "conductor", "agent": "claude", "agent_status": "done", "state_change_seq": seq},
            ]}))
            .unwrap(),
        )
        .agents;
        for row in &mut agents {
            row.lineage_session = crate::engine::tokens::session_digest(&row.pane_id);
        }
        runtime.snapshot.navigator.agents = agents;
        runtime.refresh_agent_lineage();
        runtime.refresh_pane_read_state();
    };
    finished(&mut runtime, 1);
    for (kind, data) in [
        ("window_thread", serde_json::json!({"threads": [thread]})),
        (
            "phone_viewing",
            serde_json::json!({"pane_ids": [], "threads": [thread]}),
        ),
    ] {
        runtime.dispatch_json(&event(kind, data));
        assert!(
            row(&runtime, "conductor").0 && row(&runtime, "kept").0,
            "{kind}"
        );
    }
}

//! Capture ownership through the real link, browser-state and ask paths.
use super::*;
use crate::StillAsk;

const NEW: &str = "b0000000000000000000000000000002";
const OLD: &str = "a0000000000000000000000000000001";

fn prepared() -> Fixture {
    let fixture = conducting();
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        runtime.workspace_views = Some(
            WorkspaceViewStore::open(fixture._root.path().join("views.json"), Default::default()).0,
        );
        command(
            &mut runtime,
            "sender",
            json!({"op":"create", "title":"Pictures"}),
        )
        .unwrap();
        without_gate(&mut runtime);
        command(&mut runtime, "sender", plan()).unwrap();
        command(&mut runtime, "sender", json!({"op":"start"})).unwrap();
        let actor = crate::runtime::delivery::tests::observed(&runtime, "recipient").actor;
        register(
            &mut runtime,
            crate::coordination::AgentRecord {
                id: "agent-2".into(),
                name: Some("worker".into()),
                machine: crate::node::TEST_NODE.into(),
                host_scope: crate::node::TEST_NODE.into(),
                native_machine: crate::node::TEST_NODE.into(),
                session: "worker-session".into(),
                instance: actor.pane_id.clone(),
                pane: actor.pane_id.clone(),
                parent: Some("agent-1".into()),
                origin: None,
                project: None,
                actor,
                ended: false,
                ended_explicitly: false,
                terminal_id: None,
                forked: false,
                successor: None,
                end: None,
                said_at: None,
                child_turn: None,
            },
        );
        command(
            &mut runtime,
            "sender",
            json!({"op":"node", "node":"cause",
            "patch":{"status":"working", "agent_id":"agent-2"}}),
        )
        .unwrap();
    }
    fixture
}

fn key() -> (String, String) {
    (crate::node::TEST_NODE.into(), PROJECT.into())
}

fn page(runtime: &mut Runtime, address: &str) -> String {
    let id = runtime
        .change_front_layout(&key(), |layout, stamp| {
            let display = layout.new_browser_display(address, 7);
            let id = display.id.clone();
            let area = layout.active_area().id.clone();
            layout.insert(&area, display, stamp)?;
            Ok((id, true))
        })
        .unwrap();
    runtime.link_mission_view(&key(), &id, "recipient", 10);
    id
}

fn drawn(runtime: &mut Runtime, id: &str, loads: u64) {
    runtime.record_browser_state(
        serde_json::from_value(json!({
            "workspace":{"device_id":crate::node::TEST_NODE,"path":PROJECT},
            "display_id":id, "url":"https://example.test/made", "title":"Made",
            "load":7, "loading":false, "shown":true, "loads":loads,
        }))
        .unwrap(),
    );
}

fn ask(runtime: &mut Runtime) -> StillAsk {
    let mut asks = runtime.take_still_work(None).asks;
    assert_eq!(asks.len(), 1);
    asks.remove(0)
}

fn picture(runtime: &Runtime) -> Option<&str> {
    runtime.missions.book.get("mission-1").unwrap().nodes[0]
        .views
        .iter()
        .find_map(|link| link.still.as_ref().map(|still| still.name.as_str()))
}

/// N1: evict, prune, relink the same still-open display, keep new, finish
/// old. Neither an old completion nor a repeated keep may replace the new.
#[test]
fn an_evicted_relinked_pages_old_completion_cannot_replace_its_new_picture() {
    let fixture = prepared();
    let mut runtime = fixture.runtime.lock().unwrap();
    let id = page(&mut runtime, "https://example.test/made");
    drawn(&mut runtime, &id, 1);
    let old = ask(&mut runtime);
    // File links evict the page without asking any new picture themselves.
    for n in 0..crate::missions::VIEW_LINK_LIMIT {
        let file = project_view(&mut runtime, &format!("/checkouts/fixture/{n}.md"));
        runtime.link_mission_view(&key(), &file, "recipient", 20 + n as u64);
    }
    assert!(runtime.take_still_work(None).asks.is_empty());
    runtime.link_mission_view(&key(), &id, "recipient", 40);
    let new = ask(&mut runtime);
    runtime.keep_page_still(&new, NEW, 50).unwrap();
    assert_eq!(
        runtime.keep_page_still(&old, OLD, 60),
        Err("still_superseded")
    );
    assert!(new.turn > old.turn);
    assert_eq!(
        runtime.keep_page_still(&new, OLD, 70),
        Err("still_superseded")
    );
    assert_eq!(picture(&runtime), Some(NEW));
}

/// Relinking a page starts a new owner even without eviction or a changed
/// display id. Reload debt uses that same process-wide identity floor.
#[test]
fn a_relinked_page_and_a_new_load_never_accept_an_old_owners_payment() {
    let fixture = prepared();
    let mut runtime = fixture.runtime.lock().unwrap();
    let id = page(&mut runtime, "https://example.test/made");
    drawn(&mut runtime, &id, 1);
    let old = ask(&mut runtime);
    runtime.link_mission_view(&key(), &id, "recipient", 20);
    let relinked = ask(&mut runtime);
    assert_eq!(
        runtime.keep_page_still(&old, OLD, 30),
        Err("still_superseded")
    );
    // A later load starts before this completion. It must remain owed.
    drawn(&mut runtime, &id, 2);
    let reload = ask(&mut runtime);
    runtime.keep_page_still(&relinked, OLD, 40).unwrap();
    assert!(runtime.page_owes_still(&key(), &id));
    runtime.keep_page_still(&reload, NEW, 50).unwrap();
    assert!(!runtime.page_owes_still(&key(), &id));
    assert_eq!(picture(&runtime), Some(NEW));
}

/// The node's attempt can be set back to the old number. Saving the first
/// change retires that owner before its identical key can appear again.
#[test]
fn a_node_attempt_reset_rejects_old_work_even_when_the_attempt_number_returns() {
    let fixture = prepared();
    let mut runtime = fixture.runtime.lock().unwrap();
    let id = page(&mut runtime, "https://example.test/made");
    drawn(&mut runtime, &id, 1);
    let old = ask(&mut runtime);
    for attempts in [1, 0] {
        command(
            &mut runtime,
            "sender",
            json!({"op":"node","node":"cause",
            "patch":{"attempts":attempts}}),
        )
        .unwrap();
    }
    assert_eq!(
        runtime.keep_page_still(&old, OLD, 30),
        Err("still_superseded")
    );
    drawn(&mut runtime, &id, 2);
    let new = ask(&mut runtime);
    runtime.keep_page_still(&new, NEW, 40).unwrap();
    assert_eq!(
        runtime.keep_page_still(&old, OLD, 50),
        Err("still_superseded")
    );
    assert_eq!(picture(&runtime), Some(NEW));
}

/// Reopening the node or the mission starts new work under the same link.
/// Mission removal has no owner into which a completion may be kept.
#[test]
fn reopened_nodes_and_missions_and_removed_missions_retire_their_capture_owners() {
    let fixture = prepared();
    let mut runtime = fixture.runtime.lock().unwrap();
    let id = page(&mut runtime, "https://example.test/made");
    drawn(&mut runtime, &id, 1);
    let old = ask(&mut runtime);
    for status in ["done", "working"] {
        command(
            &mut runtime,
            "sender",
            json!({"op":"node","node":"cause",
            "patch":{"status":status}}),
        )
        .unwrap();
    }
    assert_eq!(
        runtime.keep_page_still(&old, OLD, 30),
        Err("still_superseded")
    );
    drawn(&mut runtime, &id, 2);
    let old = ask(&mut runtime);
    runtime.missions.book.get_mut("mission-1").unwrap().status = MissionStatus::Done;
    runtime.save_missions();
    command(
        &mut runtime,
        "sender",
        json!({"op":"reopen","mission":"mission-1"}),
    )
    .unwrap();
    assert_eq!(
        runtime.keep_page_still(&old, OLD, 40),
        Err("still_superseded")
    );
    drawn(&mut runtime, &id, 3);
    let new = ask(&mut runtime);
    runtime.keep_page_still(&new, NEW, 50).unwrap();
    drawn(&mut runtime, &id, 4);
    let removed = ask(&mut runtime);
    let mission = runtime.missions.book.missions.remove(0);
    runtime.save_missions();
    assert_eq!(
        runtime.keep_page_still(&removed, OLD, 60),
        Err("still_superseded")
    );
    // Restoring the same mission/node/link key cannot revive its old ask.
    runtime.missions.book.missions.push(mission);
    runtime.save_missions();
    drawn(&mut runtime, &id, 5);
    let restored = ask(&mut runtime);
    assert_eq!(
        runtime.keep_page_still(&removed, OLD, 70),
        Err("still_superseded")
    );
    runtime.keep_page_still(&restored, NEW, 80).unwrap();
}

/// A restart restores kept names, never a queued or in-flight request.
/// Its fresh process may number from one because no old worker survives it.
#[test]
fn restarting_restores_the_picture_but_no_capture_request() {
    use crate::mission_store::{MissionFiles, MissionStore, Restored};
    let state = tempfile::tempdir().unwrap();
    {
        let fixture = prepared();
        let mut runtime = fixture.runtime.lock().unwrap();
        let id = page(&mut runtime, "https://example.test/made");
        drawn(&mut runtime, &id, 1);
        let kept = ask(&mut runtime);
        runtime.keep_page_still(&kept, NEW, 20).unwrap();
        drawn(&mut runtime, &id, 2);
        let _in_flight = ask(&mut runtime);
        drawn(&mut runtime, &id, 3); // also leave a queued request
        MissionFiles::new(hide_kit::layout::missions_dir(state.path()), None)
            .write(&runtime.missions.book, &mut Vec::new())
            .unwrap();
    }
    let fixture = prepared();
    let mut runtime = fixture.runtime.lock().unwrap();
    let Restored::Read(book) = MissionStore::new(state.path()).restore() else {
        panic!("the saved mission reads back");
    };
    runtime.missions.book = book;
    assert!(runtime.take_still_work(None).asks.is_empty());
    assert_eq!(picture(&runtime), Some(NEW));
    let id = page(&mut runtime, "https://example.test/made");
    drawn(&mut runtime, &id, 1);
    let fresh = ask(&mut runtime);
    runtime.keep_page_still(&fresh, OLD, 30).unwrap();
    assert_eq!(picture(&runtime), Some(OLD));
}

/// A timed-out take drops its answer future, but its blocking completion
/// still owns the ask. Order that continuation explicitly without sleeping
/// for the production deadline; even an abandoned answer cannot keep old.
#[test]
fn an_abandoned_takes_blocking_completion_cannot_keep_into_a_relinked_owner() {
    let fixture = prepared();
    let (id, old) = {
        let mut runtime = fixture.runtime.lock().unwrap();
        let id = page(&mut runtime, "https://example.test/made");
        drawn(&mut runtime, &id, 1);
        (id, ask(&mut runtime))
    };
    let (release, held) = std::sync::mpsc::channel();
    let (answer, abandoned) = std::sync::mpsc::channel();
    let core = Arc::clone(&fixture.runtime);
    let late = std::thread::spawn(move || {
        held.recv().unwrap();
        let result = core.lock().unwrap().keep_page_still(&old, OLD, 40);
        let _ = answer.send(result);
        result
    });
    drop(abandoned); // the deadline discarded the answer, not the worker
    {
        let mut runtime = fixture.runtime.lock().unwrap();
        runtime.link_mission_view(&key(), &id, "recipient", 20);
        let new = ask(&mut runtime);
        runtime.keep_page_still(&new, NEW, 30).unwrap();
    }
    release.send(()).unwrap();
    assert_eq!(late.join().unwrap(), Err("still_superseded"));
    assert_eq!(picture(&fixture.runtime.lock().unwrap()), Some(NEW));
}

/// Defect/gate reopen events retire asks even at the bounded reopen count's
/// maximum. Their count is history, never a capture identity.
#[test]
fn a_defect_reopen_retires_capture_work_even_when_its_history_count_is_saturated() {
    let fixture = prepared();
    let mut runtime = fixture.runtime.lock().unwrap();
    let id = page(&mut runtime, "https://example.test/made");
    drawn(&mut runtime, &id, 1);
    let old = ask(&mut runtime);
    runtime.missions.book.get_mut("mission-1").unwrap().nodes[0].reopened = u8::MAX;
    command(
        &mut runtime,
        "sender",
        json!({"op":"defect", "node":"cause",
        "found_by":"fix", "line":"the new work needs another picture"}),
    )
    .unwrap();
    assert_eq!(
        runtime.keep_page_still(&old, OLD, 30),
        Err("still_superseded")
    );
    drawn(&mut runtime, &id, 2);
    let new = ask(&mut runtime);
    runtime.keep_page_still(&new, NEW, 40).unwrap();
    assert_eq!(picture(&runtime), Some(NEW));
}

/// A gate refusal starts another round of work under the same node/link.
#[test]
fn a_gate_refusal_retires_the_picture_asked_before_the_answer() {
    let fixture = conducting();
    let mut runtime = fixture.runtime.lock().unwrap();
    runtime.workspace_views = Some(
        WorkspaceViewStore::open(fixture._root.path().join("views.json"), Default::default()).0,
    );
    reached_gate(&mut runtime);
    let id = page(&mut runtime, "https://example.test/made");
    drawn(&mut runtime, &id, 1);
    let old = ask(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op":"gate", "node":"fix",
        "pass":false, "said":"another picture is needed"}),
    )
    .unwrap();
    drawn(&mut runtime, &id, 2);
    let new = ask(&mut runtime);
    runtime.keep_page_still(&new, NEW, 40).unwrap();
    assert_eq!(
        runtime.keep_page_still(&old, OLD, 50),
        Err("still_superseded")
    );
    assert_eq!(picture(&runtime), Some(NEW));
}

/// Giving the node another worker also ends the old worker's capture work.
#[test]
fn changing_a_nodes_worker_retires_its_capture_owner() {
    let fixture = prepared();
    let mut runtime = fixture.runtime.lock().unwrap();
    let id = page(&mut runtime, "https://example.test/made");
    drawn(&mut runtime, &id, 1);
    let old = ask(&mut runtime);
    command(
        &mut runtime,
        "sender",
        json!({"op":"node", "node":"cause",
        "patch":{"agent_id":null}}),
    )
    .unwrap();
    drawn(&mut runtime, &id, 2);
    let new = ask(&mut runtime);
    runtime.keep_page_still(&new, NEW, 40).unwrap();
    assert_eq!(
        runtime.keep_page_still(&old, OLD, 50),
        Err("still_superseded")
    );
}

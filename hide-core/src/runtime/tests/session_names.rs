//! A session's one name (docs/adr/0021-agent-labels.md, A session's name):
//! a rename from a row, a pane, a tab or `hide session rename` shows on the
//! session's row at once, until the agent renames the session later.
use super::*;
use std::sync::{Arc, Mutex};

use crate::links::ledger::{LedgerAnswer, LedgerUpdate, SessionIdentity};
use crate::links::worker::LinkClient;
use crate::session_names::{HideName, Load};

const PATH: &str = "/session-names";
const PANE: &str = "w-order:t1:p";
const SESSION: &str = "native-1";

/// The agent's titles as the label worker's reads give them: the newest it
/// read (`latest`) and the one the last read that reached the end left
/// (`settled`).
fn titles(latest: Option<&str>, settled: Option<&str>) -> crate::request_view::RowFacts {
    crate::request_view::RowFacts {
        native_session_id: Some(SESSION.into()),
        native_title: Some("자동 제목".into()),
        native_custom_title: latest.map(str::to_owned),
        native_custom_title_settled: settled.map(str::to_owned),
        ..Default::default()
    }
}

/// One tab whose pane runs an idle Claude in session [`SESSION`].
fn payload(facts: crate::request_view::RowFacts) -> SessionSnapshotPayload {
    let mut payload = tab_order_payload(PATH, &["w-order:t1"], &["w-order:t1"], "w-order:t1");
    let mut agents: SessionSnapshotPayload =
        crate::sidebar::owned_label_fixture(serde_json::json!({"agents":[{
            "pane_id": PANE, "agent": "claude", "agent_status": "idle", "state_change_seq": 1,
        }]}))
        .unwrap();
    agents.agents[0].facts = Some(facts);
    payload.agents = agents.agents;
    payload
}

fn started(facts: crate::request_view::RowFacts) -> (Runtime, LinkClient) {
    let (mut runtime, _) = live_tab_order_runtime(PATH);
    let client = LinkClient::open_mailbox_for_test();
    runtime.links_work.client = Some(client.clone());
    runtime.ingest_session(Ok(payload(facts)));
    (runtime, client)
}

fn session(device: &str) -> SessionIdentity {
    SessionIdentity {
        device_id: device.into(),
        agent: "claude".into(),
        session_id: SESSION.into(),
    }
}

fn rename(runtime: &mut Runtime, request: &str, name: &str) {
    runtime.dispatch_json(&explorer_event(
        "session_rename",
        serde_json::json!({"request_id": request, "session": session(""), "name": name}),
    ));
}

/// The row's title, after its machine published again (`read_machine_again`).
fn title(runtime: &mut Runtime, facts: crate::request_view::RowFacts) -> String {
    runtime.ingest_session(Ok(payload(facts)));
    runtime.snapshot.navigator.agents[0].identity_label.clone()
}

/// The names the link worker was handed to save, in order.
fn saved_names(client: &LinkClient) -> Vec<(SessionIdentity, Option<HideName>)> {
    client
        .ledger_updates_for_test()
        .into_iter()
        .filter_map(|update| match update {
            LedgerUpdate::Name { session, name } => Some((session, name)),
            _ => None,
        })
        .collect()
}

fn named(name: &str, over: Option<&str>) -> Option<HideName> {
    Some(HideName {
        name: name.into(),
        over: over.map(str::to_owned),
    })
}

#[test]
fn a_hide_name_shows_until_the_agent_renames_the_session_later() {
    let (mut runtime, client) = started(titles(Some("A"), Some("A")));
    assert_eq!(runtime.snapshot.navigator.agents[0].identity_label, "A");
    rename(&mut runtime, "r1", "  결제 버그 고치기 ");
    let receipt = runtime.snapshot.status.session_rename.clone().unwrap();
    assert_eq!((&*receipt.request_id, &*receipt.phase), ("r1", "succeeded"));
    assert_eq!(
        saved_names(&client),
        [(
            session(crate::node::TEST_NODE),
            named("결제 버그 고치기", Some("A"))
        )]
    );
    assert_eq!(
        title(&mut runtime, titles(Some("A"), Some("A"))),
        "결제 버그 고치기"
    );
    // A read that starts over reads the agent's older rename first: until it
    // reaches the end, the agent's title is still the one Hide named over.
    assert_eq!(
        title(&mut runtime, titles(Some("A0"), Some("A"))),
        "결제 버그 고치기"
    );
    // The agent renamed the session after Hide did, and its name wins.
    assert_eq!(title(&mut runtime, titles(Some("B"), Some("B"))), "B");
}

#[test]
fn an_empty_name_takes_the_session_back_to_its_automatic_name() {
    let (mut runtime, client) = started(titles(None, None));
    assert_eq!(
        runtime.snapshot.navigator.agents[0].identity_label,
        "자동 제목"
    );
    rename(&mut runtime, "r1", "이름");
    assert_eq!(title(&mut runtime, titles(None, None)), "이름");
    rename(&mut runtime, "r2", " ");
    assert_eq!(
        runtime
            .snapshot
            .status
            .session_rename
            .as_ref()
            .unwrap()
            .phase,
        "succeeded"
    );
    assert_eq!(title(&mut runtime, titles(None, None)), "자동 제목");
    assert_eq!(
        saved_names(&client),
        [
            (session(crate::node::TEST_NODE), named("이름", None)),
            (session(crate::node::TEST_NODE), None),
        ]
    );
}

#[test]
fn a_session_no_row_or_ledger_knows_is_refused_and_a_bad_name_too() {
    let (mut runtime, client) = started(titles(None, None));
    runtime.dispatch_json(&explorer_event(
        "session_rename",
        serde_json::json!({"request_id": "r1", "name": "이름", "session":
            {"device_id": "", "agent": "claude", "session_id": "someone-else"}}),
    ));
    assert_eq!(
        runtime
            .snapshot
            .status
            .session_rename
            .as_ref()
            .unwrap()
            .phase,
        "failed"
    );
    assert!(
        runtime
            .snapshot
            .status
            .diagnostics
            .iter()
            .any(|entry| entry.kind == "session.rename.failed")
    );
    assert_eq!(
        runtime.rename_session(&session(""), "a\nb", None),
        Err("session_name_invalid")
    );
    assert!(saved_names(&client).is_empty());
    // A name the link worker's mailbox cannot take is refused, not shown
    // until the next start.
    runtime.links_work.client = Some(LinkClient::full_mailbox_for_test());
    rename(&mut runtime, "r2", "저장 못 할 이름");
    assert_eq!(
        runtime
            .snapshot
            .status
            .session_rename
            .as_ref()
            .unwrap()
            .phase,
        "failed"
    );
    assert_eq!(title(&mut runtime, titles(None, None)), "자동 제목");
}

#[test]
fn a_device_sessions_name_is_kept_here_and_laid_on_its_rows() {
    let (mut runtime, client) = started(titles(None, None));
    // `hide session rename` of a session of the device no row shows: the
    // ledger knows it, with no manual title of the agent's.
    let device = session("device-b");
    assert_eq!(
        runtime.rename_session(&device, "기기 세션", Some(None)),
        Ok(named("기기 세션", None))
    );
    assert_eq!(saved_names(&client), [(device, named("기기 세션", None))]);
    let mut published = payload(titles(None, None));
    runtime.observe_device_session("device-b", &mut published, None);
    let row = crate::sidebar::project_agent(published.agents.remove(0)).unwrap();
    assert_eq!(row.identity_label, "기기 세션");
    // This machine's session of the same id is another session.
    assert_eq!(
        runtime.snapshot.navigator.agents[0].identity_label,
        "자동 제목"
    );
}

#[test]
fn renaming_a_tab_that_holds_an_agent_renames_its_session() {
    let (mut runtime, client) = started(titles(None, None));
    runtime.rename_tab(RenameTabPayload {
        request_id: "tab".into(),
        tab_id: "w-order:t1".into(),
        label: "탭에서 지은 이름".into(),
    });
    let receipt = runtime.snapshot.status.tab_rename.as_ref().unwrap();
    assert_eq!(
        (&*receipt.request_id, &*receipt.phase),
        ("tab", "succeeded")
    );
    assert_eq!(
        saved_names(&client),
        [(
            session(crate::node::TEST_NODE),
            named("탭에서 지은 이름", None)
        )]
    );
    assert_eq!(title(&mut runtime, titles(None, None)), "탭에서 지은 이름");
}

/// Retention that removes a named session takes the name off the row that
/// still draws it: its machine publishes again.
#[test]
fn a_pruned_sessions_row_is_drawn_again_with_its_automatic_name() {
    let (mut runtime, _client) = started(titles(None, None));
    rename(&mut runtime, "r1", "이름");
    assert_eq!(title(&mut runtime, titles(None, None)), "이름");
    runtime.take_republish_request();
    runtime.ingest_link_pruned(vec![session(crate::node::TEST_NODE)]);
    assert!(runtime.take_republish_request());
    assert_eq!(title(&mut runtime, titles(None, None)), "자동 제목");
    // A pruned session that held no name asks for nothing.
    runtime.ingest_link_pruned(vec![session(crate::node::TEST_NODE)]);
    assert!(!runtime.take_republish_request());
}

/// A read of the saved names that failed is read again by the first publish
/// after its wait, and the rows show what it brings.
#[test]
fn a_failed_read_of_the_saved_names_is_read_again_by_a_later_publish() {
    let (runtime, _client) = started(titles(None, None));
    let runtime = Arc::new(Mutex::new(runtime));
    let mut guard = runtime.lock().unwrap();
    guard.install_worker_context(
        Arc::downgrade(&runtime),
        crate::handle::ChangeNotifier::noop(),
    );
    guard.ingest_session_names(Err("ledger_rpc_capacity".into()));
    title(&mut guard, titles(None, None));
    assert_eq!(guard.session_names.load, Load::Idle, "inside its wait");
    // The wait has passed.
    guard.session_names.retry_at_ms = 0;
    title(&mut guard, titles(None, None));
    assert_eq!(guard.session_names.load, Load::Loading);
    // The link worker's answer.
    guard.ingest_session_names(Ok(LedgerAnswer::SessionNames(vec![(
        session(crate::node::TEST_NODE),
        named("저장된 이름", None).unwrap(),
    )])));
    assert_eq!(title(&mut guard, titles(None, None)), "저장된 이름");
}

/// A name given before a restart shows after it: the next core reads it
/// from the ledger its link worker opens.
#[test]
fn a_name_given_before_a_restart_shows_after_it() {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    hide_platform::fs::private::create_dir_all(&state).unwrap();
    let start = || {
        let (mut runtime, _) = live_tab_order_runtime(PATH);
        runtime.state_path = state.join("app.json");
        let runtime = Arc::new(Mutex::new(runtime));
        runtime.lock().unwrap().install_worker_context(
            Arc::downgrade(&runtime),
            crate::handle::ChangeNotifier::noop(),
        );
        let worker = crate::runtime::links::spawn_worker(
            &runtime,
            crate::handle::ChangeNotifier::noop(),
        )
        .unwrap();
        runtime
            .lock()
            .unwrap()
            .ingest_session(Ok(payload(titles(None, None))));
        wait_for("the saved names read", || {
            runtime.lock().unwrap().session_names.load == Load::Ready
        });
        (runtime, worker)
    };
    let (runtime, worker) = start();
    rename(&mut runtime.lock().unwrap(), "r1", "재시작 뒤 이름");
    let store = hide_kit::layout::links_store(&state);
    wait_for("the name in the ledger", || {
        rusqlite::Connection::open(&store)
            .and_then(|connection| {
                connection.query_row(
                    "SELECT hide_name FROM ledger_titles WHERE id=?1",
                    [SESSION],
                    |row| row.get::<_, Option<String>>(0),
                )
            })
            .is_ok_and(|name| name.as_deref() == Some("재시작 뒤 이름"))
    });
    drop(worker);
    drop(runtime);
    let (runtime, _worker) = start();
    assert_eq!(
        title(&mut runtime.lock().unwrap(), titles(None, None)),
        "재시작 뒤 이름"
    );
}

//! The Overview's 모아보기 as the runtime feeds and opens it
//! (docs/ui-behavior/dashboard.md): what an agent's open, a web server and an
//! add put there, and that a page opened whole and the View that shows it
//! are one page.

use super::unseen_views::{CHECKOUT, fixture, key};
use super::*;
use crate::model::{
    DashboardPageRow, DashboardPageState, DashboardView, ListeningPortSnapshot,
    ListeningPortsSnapshot, WebPage,
};
use crate::view_layout::{ExternalFile, ExternalKind};
use crate::workspace_control::Action;
use serde_json::json;

const MADE: &str = "/checkouts/fixture/reports/spend.html";
const STILL: &str = "a0000000000000000000000000000001";
const GRANT: &str = "0123456789abcdef0123456789abcdef";

fn gathered() -> (tempfile::TempDir, Arc<Mutex<Runtime>>) {
    let (root, runtime) = fixture(false);
    install(&mut runtime.lock().unwrap(), root.path());
    (root, runtime)
}

/// The list as a start reads it back.
fn install(runtime: &mut Runtime, root: &Path) {
    let (store, book) = crate::dashboard::restore(root.join("dashboard.json"));
    runtime.install_dashboard(store, book);
    runtime.sync_workspace_view();
}

/// `hide browser open <url>` from the sender's pane, as the daemon applies it.
fn agent_opens(runtime: &mut Runtime, url: &str) -> String {
    let load = runtime.next_browser_load();
    let view = runtime
        .change_front_layout(&key(), |layout, stamp| {
            let display = layout.new_browser_display(url, load);
            let id = display.id.clone();
            let area = layout.active_area().id.clone();
            layout.insert(&area, display, stamp)?;
            Ok((id, true))
        })
        .unwrap();
    let action = Action::OpenBrowser {
        url: url.into(),
        area_id: None,
        new_target: false,
    };
    runtime.stamp_control_opener(&key(), "sender", &action, &view);
    runtime.sync_workspace_view();
    view
}

fn made() -> String {
    hide_platform::path::to_file_url(MADE, "")
}

fn rows(runtime: &Runtime) -> &[DashboardPageRow] {
    &runtime.snapshot.dashboard.pages
}

fn only(runtime: &Runtime) -> DashboardPageRow {
    let [row] = rows(runtime) else {
        panic!("one page, not {:?}", rows(runtime));
    };
    row.clone()
}

fn send(runtime: &mut Runtime, kind: &str, payload: serde_json::Value) {
    runtime.dispatch_json(&explorer_event(kind, payload));
    runtime.sync_workspace_view();
}

/// Opens the page whole, as the tab asks: the View the answer names.
fn whole(runtime: &mut Runtime, id: &str) -> DashboardView {
    send(
        runtime,
        "dashboard_open",
        json!({"id": id, "request_id": "r1"}),
    );
    let answer = runtime.snapshot.dashboard.answers.last().unwrap().clone();
    assert_eq!(answer.reason, None);
    answer.view.unwrap()
}

/// What a window's page of `view` reports once it has drawn.
fn drawn(runtime: &mut Runtime, view: &DashboardView, url: &str) {
    let load = runtime
        .view_display(
            &(view.device_id.clone(), view.path.clone()),
            &view.display_id,
        )
        .unwrap()
        .load;
    runtime.record_browser_state(
        serde_json::from_value(json!({
            "workspace": {"device_id": view.device_id, "path": view.path},
            "display_id": view.display_id, "url": url, "title": "11월 지출 정리",
            "load": load, "loading": false, "shown": true, "loads": 1,
        }))
        .unwrap(),
    );
    runtime.sync_workspace_view();
}

/// The machine's reading of its ports.
fn listening(runtime: &mut Runtime, ports: &[(u16, Option<WebPage>)]) {
    runtime.ingest_listening_ports(ListeningPortsSnapshot {
        entries: ports
            .iter()
            .map(|(port, web)| ListeningPortSnapshot {
                host: "127.0.0.1".into(),
                port: *port,
                cwd: format!("{CHECKOUT}/web"),
                web: *web,
            })
            .collect(),
        unavailable_reason: None,
    });
}

/// The View a checkout's list names, which an agent and the desk see.
fn listed_views(runtime: &Runtime) -> Vec<String> {
    let store = runtime.workspace_views.as_ref().unwrap();
    let view = store.views.get(crate::node::TEST_NODE, CHECKOUT).unwrap();
    view.views().map(|display| display.id.clone()).collect()
}

/// The page an agent opened and closed is still here with its picture after
/// a restart: the list, not the View, holds it.
#[test]
fn a_page_an_agent_opened_and_closed_is_listed_with_its_picture_after_a_restart() {
    let (root, runtime) = gathered();
    let mut runtime = runtime.lock().unwrap();
    let view = agent_opens(&mut runtime, &made());
    drawn(
        &mut runtime,
        &DashboardView {
            device_id: key().0,
            path: key().1,
            display_id: view.clone(),
        },
        &made(),
    );
    let ask = runtime.take_still_work(None).asks.remove(0);
    runtime.keep_page_still(&ask, STILL, 50).unwrap();
    send(
        &mut runtime,
        "view_layout",
        json!({"workspace": {"device_id": key().0, "path": key().1}, "action": "close", "display_id": view}),
    );
    assert!(listed_views(&runtime).is_empty());

    runtime.dashboard = Default::default();
    install(&mut runtime, root.path());
    let page = only(&runtime);
    assert_eq!(page.group, crate::dashboard::Group::Made);
    assert_eq!(page.label, "spend.html");
    assert_eq!(page.title.as_deref(), Some("11월 지출 정리"));
    assert_eq!(page.still.as_deref(), Some(STILL));
    assert_eq!(page.checkout_path.as_deref(), Some(CHECKOUT));
}

/// A page opened whole with no View of it is held on no desk; opening it as
/// a View takes that very page there, and whole again is that View.
#[test]
fn a_page_whole_and_as_a_view_is_one_page_with_nothing_loaded_again() {
    let (_root, runtime) = gathered();
    let mut runtime = runtime.lock().unwrap();
    listening(&mut runtime, &[(3000, Some(WebPage::Http))]);
    let id = only(&runtime).id;

    let first = whole(&mut runtime, &id);
    assert_eq!(first.path, CHECKOUT);
    assert!(listed_views(&runtime).is_empty(), "held on no desk");
    let row = runtime.snapshot.browser_views.clone();
    let [held] = row.as_slice() else {
        panic!("one page is drawn, not {row:?}")
    };
    assert_eq!(held.view_id, first.display_id);
    let load = held.load;

    send(&mut runtime, "dashboard_view", json!({"id": id}));
    assert_eq!(listed_views(&runtime), [first.display_id.clone()]);
    let row = runtime.snapshot.browser_views.clone();
    let [placed] = row.as_slice() else {
        panic!("still one page, not {row:?}")
    };
    assert_eq!((&placed.view_id, placed.load), (&first.display_id, load));

    assert_eq!(whole(&mut runtime, &id), first);
    assert_eq!(runtime.snapshot.browser_views.len(), 1);
}

/// A page that sent the operator on to a sign-in is that same page the next
/// time it is opened, not a second one at its old address.
#[test]
fn a_page_that_moved_on_to_a_sign_in_is_the_same_page_opened_again() {
    let (_root, runtime) = gathered();
    let mut runtime = runtime.lock().unwrap();
    send(
        &mut runtime,
        "dashboard_add",
        json!({"device_id": key().0, "url": "https://example.test/board", "request_id": "a1"}),
    );
    let id = only(&runtime).id;
    let first = whole(&mut runtime, &id);
    assert_eq!(first.path, super::super::dashboard::NO_PROJECT_PATH);
    drawn(
        &mut runtime,
        &first,
        "https://example.test/login?next=board",
    );
    assert_eq!(whole(&mut runtime, &id), first);
    assert_eq!(runtime.snapshot.browser_views.len(), 1);
}

/// A pinned server's tile follows the server by itself, and a listener that
/// is no web page is never a tile.
#[test]
fn a_pinned_server_goes_off_and_on_with_its_server() {
    let (_root, runtime) = gathered();
    let mut runtime = runtime.lock().unwrap();
    listening(&mut runtime, &[(3000, Some(WebPage::Http)), (5432, None)]);
    let page = only(&runtime);
    assert_eq!(
        (page.label.as_str(), page.state),
        ("localhost:3000", DashboardPageState::On)
    );
    send(
        &mut runtime,
        "dashboard_pin",
        json!({"id": page.id, "on": true}),
    );

    listening(&mut runtime, &[]);
    let off = only(&runtime);
    assert_eq!(off.state, DashboardPageState::Off);
    assert!(off.stopped_unix_ms.is_some());

    // A reading that failed says nothing of what listens.
    listening(&mut runtime, &[(3000, Some(WebPage::Http))]);
    runtime.ingest_listening_ports(ListeningPortsSnapshot {
        entries: Vec::new(),
        unavailable_reason: Some("no reading".into()),
    });
    assert_eq!(only(&runtime).state, DashboardPageState::On);
}

/// Taking a page off the list leaves the View that shows it where it is,
/// and closes the one held for the list alone.
#[test]
fn a_page_taken_off_the_list_leaves_its_view_and_lets_its_held_page_go() {
    let (_root, runtime) = gathered();
    let mut runtime = runtime.lock().unwrap();
    let view = agent_opens(&mut runtime, &made());
    let id = only(&runtime).id;
    send(&mut runtime, "dashboard_remove", json!({"id": id}));
    assert!(rows(&runtime).is_empty());
    assert_eq!(listed_views(&runtime), [view]);

    listening(&mut runtime, &[(3000, Some(WebPage::Http))]);
    let server = only(&runtime).id;
    whole(&mut runtime, &server);
    assert_eq!(runtime.snapshot.browser_views.len(), 2);
    send(&mut runtime, "dashboard_remove", json!({"id": server}));
    assert_eq!(runtime.snapshot.browser_views.len(), 1);
    listening(&mut runtime, &[(3000, Some(WebPage::Http)), (3001, None)]);
    assert!(rows(&runtime).is_empty(), "it stays off while it runs");
}

/// The page in a delegated child's View is an agent's as much as its
/// parent's, and an address an agent opened is no page it made.
#[test]
fn only_the_html_an_agent_opened_is_a_page_it_made() {
    let (_root, runtime) = gathered();
    let mut runtime = runtime.lock().unwrap();
    agent_opens(&mut runtime, "https://example.test/docs");
    agent_opens(&mut runtime, "http://localhost:4000/");
    assert!(rows(&runtime).is_empty());
    agent_opens(&mut runtime, &made());
    assert_eq!(only(&runtime).label, "spend.html");
}

/// An outside file an agent showed is listed by its grant, keeps that grant
/// once its View closed, and its picture is taken when a window draws it.
#[test]
fn an_outside_page_keeps_its_grant_and_takes_its_picture() {
    let (_root, runtime) = gathered();
    let mut runtime = runtime.lock().unwrap();
    let load = runtime.next_browser_load();
    let view = runtime
        .change_front_layout(&key(), |layout, stamp| {
            let mut file = ExternalFile::admitted(GRANT, "today.html", ExternalKind::Html).unwrap();
            file.agent_opened = true;
            let display = layout.new_external_display(file, load);
            let id = display.id.clone();
            let area = layout.active_area().id.clone();
            layout.insert(&area, display, stamp)?;
            Ok((id, true))
        })
        .unwrap();
    let action = Action::OpenExternal {
        grant: GRANT.into(),
        name: "today.html".into(),
        kind: ExternalKind::Html,
    };
    runtime.stamp_control_opener(&key(), "sender", &action, &view);
    runtime.sync_workspace_view();
    assert_eq!(only(&runtime).grant.as_deref(), Some(GRANT));

    send(
        &mut runtime,
        "external_page_state",
        json!({"workspace": {"device_id": key().0, "path": key().1}, "display_id": view,
            "load": load, "loading": false, "failed": false, "shown": true, "loads": 1}),
    );
    let ask = runtime.take_still_work(None).asks.remove(0);
    runtime.keep_page_still(&ask, STILL, 50).unwrap();
    send(
        &mut runtime,
        "view_layout",
        json!({"workspace": {"device_id": key().0, "path": key().1}, "action": "close", "display_id": view}),
    );
    assert_eq!(only(&runtime).still.as_deref(), Some(STILL));
    assert_eq!(runtime.snapshot.external_grants, [GRANT]);
}

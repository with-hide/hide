//! A key and a press leave the screen in order but reach the core by two
//! ways: the press itself, and the word of the node that took the key
//! (`TerminalReport::Input`), which can come later than a press made after
//! the key. The later of the two holds the keyboard. The keys here pass the
//! real router, which is where a screen's keys and the core's moves meet;
//! each test hands the core the node's word itself, so the order under test
//! never depends on the scheduler (docs/TESTING.md).

use super::session_navigation::split_tab_payload;
use super::*;
use hide_node::terminal::router::Router;
use hide_node_link::terminal::{KeyTarget, ReportSink, ScreenInput, TerminalNode};
use serde_json::json;

/// This machine's node: it keeps what the core told it of the keyboard.
#[derive(Default)]
struct Node(Mutex<Vec<Option<String>>>);

impl TerminalNode for Node {
    fn control(&self, control: TerminalControl) {
        if let TerminalControl::Focus { pane } = control {
            self.0.lock().unwrap().push(pane);
        }
    }
    fn type_into(&self, _: KeyTarget, _: ScreenInput, _: u64) {}
    fn view(&self, _: &str, _: GridSize, _: bool) {}
    fn redraw(&self, _: &str) {}
}

struct Nowhere;

impl hide_node::terminal::OutputSink for Nowhere {
    fn output(&self, _: &str, _: &[u8], _: bool) {}
    fn forget(&self, _: &str) {}
    fn clipboard(&self, _: &str, _: &[u8]) {}
    fn key_refused(&self, _: &str, _: &'static str, _: hide_node::terminal::KeySenders) -> bool {
        false
    }
}

impl ReportSink for Nowhere {
    fn report(&self, _: TerminalReport) {}
}

fn routed(runtime: &mut Runtime) -> (Arc<Router>, Arc<Node>) {
    let node = Arc::new(Node::default());
    let router = Arc::new(Router::new(
        Arc::clone(&node) as _,
        Arc::new(Nowhere),
        Arc::new(Nowhere),
    ));
    runtime.set_terminals(Arc::clone(&router) as _);
    (router, node)
}

/// A screen's key into `pane`.
fn type_key(router: &Router, pane: &str) {
    router.type_into(
        KeyTarget::Pane(pane.to_owned()),
        ScreenInput::Keys(b"a".to_vec()),
        1,
    );
}

/// The word of the node that took a key into `pane` reaches the core.
fn word_arrives(runtime: &mut Runtime, pane: &str) {
    typed_into(runtime, pane, false);
}

fn event(kind: &str, payload: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&json!({"schema_version": SCHEMA_VERSION, "kind": kind, "payload": payload}))
        .unwrap()
}

type Place = (Option<String>, Option<String>, Option<String>);

/// Where the operator is: the checkout in front, its tab and the keyboard.
fn place(runtime: &Runtime) -> Place {
    (
        runtime.snapshot.navigator.focused_checkout_id.clone(),
        runtime.focused_visible_tab_id(),
        runtime.snapshot.terminal.pane_id.clone(),
    )
}

const PATH: &str = "/private/tmp/hide-late-key";
const OTHER: &str = "/private/tmp/hide-late-key-other";

/// Tab `t1` with `w-order:a`, which has the keyboard, beside `w-order:b`,
/// tab `t2` with `w-order:c`, and a second project with no tab.
fn split_tab() -> (Runtime, String, String) {
    let (mut runtime, checkout) = live_tab_order_runtime(PATH);
    let mut other = runtime.snapshot.ui_state.workspace_registrations[0].clone();
    other.id = "workspace:other".to_owned();
    other.label = "other".to_owned();
    other.path = OTHER.to_owned();
    runtime
        .snapshot
        .ui_state
        .workspace_registrations
        .push(other);
    runtime.rebuild_catalog();
    runtime.ingest_session(Ok(split_tab_payload(PATH, "w-order:a")));
    let other = workspace::checkout_id_for_path("workspace:other", Path::new(OTHER));
    (runtime, checkout, other)
}

/// Whatever the press after the key was, the node's late word undoes
/// nothing, then or once the engine's next session is read.
#[test]
fn a_key_typed_before_a_press_never_takes_the_keyboard_back() {
    let (_, checkout, other) = split_tab();
    let presses = [
        ("another tab", focus_tab_event(&checkout, "w-order:t2")),
        (
            "the pane the core still had",
            operator_focus_event("w-order:a"),
        ),
        (
            "the tab the core still showed",
            focus_tab_event(&checkout, "w-order:t1"),
        ),
        (
            "another project",
            event(
                "focus_checkout",
                json!({"workspace_id": "workspace:other", "checkout_id": other}),
            ),
        ),
    ];
    for (name, press) in presses {
        let (mut runtime, ..) = split_tab();
        let (router, _) = routed(&mut runtime);
        type_key(&router, "w-order:b");
        assert!(runtime.dispatch_json(&press), "{name}");
        assert_eq!(runtime.snapshot.status.last_error, None, "{name}");
        let pressed = place(&runtime);
        assert_ne!(pressed.2.as_deref(), Some("w-order:b"), "{name}");

        word_arrives(&mut runtime, "w-order:b");
        assert_eq!(place(&runtime), pressed, "{name}: the late word");
        runtime.ingest_session(Ok(split_tab_payload(PATH, "w-order:a")));
        assert_eq!(
            place(&runtime),
            pressed,
            "{name}: the engine's next session"
        );
    }
}

/// A tab that opens comes forward by the engine's answer, not by
/// the press, and the late word of a key typed before it leaves it there.
#[test]
fn a_key_typed_before_a_new_tab_opened_leaves_the_new_tab_in_front() {
    let (mut runtime, _) = live_tab_order_runtime(PATH);
    let old = ["w-order:t1"];
    let both = ["w-order:t1", "w-order:t2"];
    runtime.ingest_session(Ok(tab_order_payload(PATH, &old, &old, "w-order:t1")));
    let (router, _) = routed(&mut runtime);
    type_key(&router, "w-order:t1:p");
    runtime.complete_lane_tab(
        RemoteControlAction::CreateTab {
            workspace_id: "w-order".to_owned(),
            cwd: PATH.to_owned(),
            label: "2".to_owned(),
            area_id: None,
            group_id: None,
            admission_id: None,
        },
        Ok(live::RemoteControlOutcome::Acknowledged {
            created_tab_id: Some("w-order:t2".to_owned()),
            created_pane_id: Some("w-order:t2:p".to_owned()),
        }),
        7,
    );
    let session = || Ok(tab_order_payload(PATH, &both, &both, "w-order:t2"));
    runtime.ingest_session(session());
    let opened = place(&runtime);
    assert_eq!(opened.2.as_deref(), Some("w-order:t2:p"));

    word_arrives(&mut runtime, "w-order:t1:p");
    runtime.ingest_session(session());
    assert_eq!(place(&runtime), opened);
}

/// A key typed after the press moves the keyboard as before, though the
/// node's word of an earlier key into the same pane was passed over: the node
/// is told where the keyboard is, so it counts that next key as a move.
#[test]
fn a_key_typed_after_the_press_still_moves_the_keyboard() {
    let (mut runtime, ..) = split_tab();
    let (router, node) = routed(&mut runtime);
    type_key(&router, "w-order:b");
    runtime.dispatch_json(&operator_focus_event("w-order:a"));
    node.0.lock().unwrap().clear();
    word_arrives(&mut runtime, "w-order:b");
    assert_eq!(place(&runtime).2.as_deref(), Some("w-order:a"));
    assert_eq!(
        node.0.lock().unwrap().last(),
        Some(&Some("w-order:a".to_owned()))
    );

    type_key(&router, "w-order:b");
    word_arrives(&mut runtime, "w-order:b");
    assert_eq!(place(&runtime).2.as_deref(), Some("w-order:b"));
}

/// Of keys typed into two panes the later one's holds the keyboard, in
/// whichever order the nodes' words arrive.
#[test]
fn of_two_typed_panes_the_later_holds_the_keyboard() {
    for words in [["w-order:b", "w-order:a"], ["w-order:a", "w-order:b"]] {
        let (mut runtime, ..) = split_tab();
        let (router, _) = routed(&mut runtime);
        type_key(&router, "w-order:a");
        type_key(&router, "w-order:b");
        for word in words {
            word_arrives(&mut runtime, word);
        }
        assert_eq!(place(&runtime).2.as_deref(), Some("w-order:b"), "{words:?}");
    }
}

/// The same on a device: its word crosses the link, so it comes later still.
/// A press on another of its panes, and one back to this machine, both hold.
#[test]
fn a_key_typed_into_a_devices_pane_takes_nothing_back_after_a_press() {
    let presses = |other: &str| {
        [
            event(
                "remote_control",
                json!({"target_id": "studio", "request_id": "r", "focus_device": true,
                       "action": "focus_pane", "pane_id": other}),
            ),
            event("focus_device", json!({"device_id": crate::node::TEST_NODE})),
        ]
    };
    for press in 0..2 {
        let (mut runtime, _, _, [typed, other]) = super::desk_views::device_tab("late-key-device");
        runtime.ensure_terminal_pane(&typed);
        let (router, _) = routed(&mut runtime);
        type_key(&router, &typed);
        runtime.dispatch_json(&presses(&other)[press]);
        assert_eq!(runtime.snapshot.status.last_error, None);
        let pressed = place(&runtime);
        word_arrives(&mut runtime, &typed);
        assert_eq!(place(&runtime), pressed);

        // Typed while the device is in front, it does move the keyboard.
        if press == 0 {
            type_key(&router, &typed);
            word_arrives(&mut runtime, &typed);
            assert_eq!(place(&runtime).2.as_deref(), Some(typed.as_str()));
        }
    }
}

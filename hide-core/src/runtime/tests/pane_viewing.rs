//! The terminal of the session open beside Desk is drawn outside its tab
//! (`터미널 ⌘J`, `docs/ui-behavior/desk.md`): the window says so with
//! `pane_viewing`, and while it does the pane is on screen for the attach
//! window and the nodes, though no tab of it is in front.

use super::*;
use hide_node_link::terminal::TerminalControl;
use serde_json::json;

/// How long the window's word holds unless it says it again, as Desk's
/// guide states it: 30 minutes.
const HOLD_MS: u64 = 30 * 60 * 1000;

fn viewing(runtime: &mut Runtime, pane: &str, on: bool) -> bool {
    runtime.dispatch_json(
        &serde_json::to_vec(&json!({
            "schema_version": SCHEMA_VERSION,
            "kind": "pane_viewing",
            "payload": {"pane_id": pane, "on": on},
        }))
        .unwrap(),
    )
}

/// A runtime holding pane `a` in a tab no window shows, its terminal
/// released as the attach window releases such a tab's.
fn released_pane() -> (Runtime, Arc<RecordedTerminals>) {
    let mut runtime = super::recent_places::runtime_with(&["a"]);
    let terminals = record_terminals(&mut runtime);
    runtime
        .snapshot
        .pane_layouts
        .push(crate::model::PaneLayoutSnapshot {
            workspace_id: "w-a".into(),
            tab_id: "c-a:tab".into(),
            focused_pane_id: "a".into(),
            zoomed: false,
            root: crate::model::PaneLayoutNodeSnapshot::Pane {
                pane_id: "a".into(),
            },
        });
    report_terminal(&mut runtime, "a", terminal_state("controlling", 1));
    runtime.track_visible_tab_attachments();
    assert_eq!(
        terminals.releases(),
        ["a"],
        "a tab nobody shows is released"
    );
    (runtime, terminals)
}

/// Shown beside Desk, a released pane attaches again and its node is told it
/// is shown; it stays attached while the window shows it and is released
/// once the window looks away, as a tab that left the attach window is.
#[test]
fn a_pane_shown_beside_desk_stays_attached_until_the_window_looks_away() {
    let (mut runtime, terminals) = released_pane();
    viewing(&mut runtime, "a", true);
    let controls = terminals.take();
    assert!(
        controls
            .iter()
            .any(|control| matches!(control, TerminalControl::Attach { pane, .. } if pane == "a")),
        "{controls:?}"
    );
    assert!(
        controls.iter().any(
            |control| matches!(control, TerminalControl::Shown { panes } if panes.iter().any(|pane| pane == "a"))
        ),
        "{controls:?}"
    );
    report_terminal(&mut runtime, "a", terminal_state("controlling", 2));
    runtime.track_visible_tab_attachments();
    assert!(
        terminals.releases().is_empty(),
        "kept while the window shows it"
    );

    viewing(&mut runtime, "a", false);
    assert_eq!(terminals.releases(), ["a"]);
}

/// A pane a Hide Bot thread's spawn made, whose holder attached it at its
/// start while no layout the core had read held it: the core dropped that one
/// report and holds the pane neither attached nor released (operator, thread
/// #80, 2026-12-10). Shown beside Desk, the core asks its node to attach it,
/// and the wheel then reaches its holder rather than waiting for a frame that
/// never comes.
#[test]
fn a_pane_the_core_never_attached_shown_beside_desk_attaches_and_takes_the_wheel() {
    let mut runtime = super::recent_places::runtime_with(&["a"]);
    let terminals = record_terminals(&mut runtime);
    runtime
        .snapshot
        .pane_layouts
        .push(crate::model::PaneLayoutSnapshot {
            workspace_id: "w-a".into(),
            tab_id: "c-a:tab".into(),
            focused_pane_id: "a".into(),
            zoomed: false,
            root: crate::model::PaneLayoutNodeSnapshot::Pane {
                pane_id: "a".into(),
            },
        });
    runtime.track_visible_tab_attachments();
    terminals.take();

    viewing(&mut runtime, "a", true);
    let controls = terminals.take();
    assert!(
        controls
            .iter()
            .any(|control| matches!(control, TerminalControl::Attach { pane, .. } if pane == "a")),
        "{controls:?}"
    );
    // Its node answers the attach with the session it holds.
    report_terminal(&mut runtime, "a", terminal_state("controlling", 1));
    runtime.dispatch_json(
        &serde_json::to_vec(&json!({
            "schema_version": SCHEMA_VERSION,
            "kind": "terminal_scroll",
            "payload": {"pane_id": "a", "direction": "up", "lines": 3, "column": 0, "row": 0, "modifiers": 0},
        }))
        .unwrap(),
    );
    let controls = terminals.take();
    assert!(
        controls
            .iter()
            .any(|control| matches!(control, TerminalControl::Scroll { pane, lines: 3, .. } if pane == "a")),
        "{controls:?}"
    );
}

/// A window that went away without saying it looks away holds the pane only
/// until its word runs out; saying it again keeps it.
#[test]
fn a_pane_the_window_stops_saying_it_shows_is_released_after_the_hold() {
    let (mut runtime, terminals) = released_pane();
    viewing(&mut runtime, "a", true);
    let said = crate::observed::now_unix_ms();
    report_terminal(&mut runtime, "a", terminal_state("controlling", 2));
    terminals.take();

    runtime.tick_pane_viewing(said + HOLD_MS - 60_000);
    assert!(terminals.releases().is_empty(), "held inside its word");

    runtime.tick_pane_viewing(said + HOLD_MS + 1);
    assert_eq!(terminals.releases(), ["a"]);
}

/// The window only says it shows a pane it draws: a pane the core does not
/// list is refused, and nothing is attached or shown for it.
#[test]
fn a_pane_the_core_does_not_list_is_not_held() {
    let (mut runtime, terminals) = released_pane();
    assert!(!viewing(&mut runtime, "gone", true));
    let controls = terminals.take();
    assert!(
        !controls.iter().any(|control| matches!(
            control,
            TerminalControl::Shown { panes } if panes.iter().any(|pane| pane == "gone")
        )),
        "{controls:?}"
    );
}

/// A session read beside another is read as it is in its own tab: a turn that
/// ends while a window shows its terminal outside its tab is no news, and one
/// that ends after the window looked away is. The pane with the keyboard
/// stays where the operator left it, keys typed into the one shown included.
#[test]
fn a_pane_shown_outside_its_tab_is_read_while_it_shows() {
    use super::read_on_look::{T1, T2, local_two_tabs, two_finished_tabs};
    use super::remote_views::{choose, row};
    let path = "/private/tmp/hide-pane-viewing-read";
    let mut runtime = two_finished_tabs(path);
    choose(&mut runtime, T1, crate::runtime::look::LookScreen::Own);
    viewing(&mut runtime, T2, true);
    runtime.ingest_session(Ok(local_two_tabs(path, [1, 2])));
    assert_eq!(row(&runtime, T2), (false, "seen".to_owned()));
    typed_into(&mut runtime, T2, true);
    assert_eq!(runtime.look.focus(), Some(T1), "no focus moved");
    assert_eq!(runtime.snapshot.focused.pane_id.as_deref(), Some(T1));

    viewing(&mut runtime, T2, false);
    runtime.ingest_session(Ok(local_two_tabs(path, [1, 3])));
    assert_eq!(row(&runtime, T2), (true, "done".to_owned()));
}

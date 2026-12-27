//! Pane geometry drawn ahead of the engine (PRD instant-pane-topology D-07..D-10,
//! D-12, B11..B19) and the terminal grid that follows the drawing at once
//! (PRD grid-ahead-of-herdr D-03..D-06, B1..B7).
//!
//! The fake engine records what left over the socket; each test hands the
//! runtime the engine's answers and session updates itself, and stands in for the
//! coordinator's republish by ingesting the session the engine last sent, so the
//! order under test never depends on the scheduler (docs/TESTING.md). The
//! assertions read what the shell draws (`pane_layouts`, the tab's pane rows)
//! and what reached the engine or a pane's PTY.

use super::control_order::diagnostic_messages;
use super::*;
use crate::sidebar::{
    SessionLayoutPanePayload, SessionLayoutRect, SessionLayoutSplitPayload, SessionPanePayload,
};

const CHECKOUT: &str = "/tmp/hide-pane-geometry";
const TAB: &str = "w-order:t1";
const LEFT: &str = "w-order:t1:p";
const RIGHT: &str = "w-order:p2";
const CREATED: &str = "w-order:p9";

fn rect(x: u16, width: u16) -> SessionLayoutRect {
    SessionLayoutRect {
        x,
        y: 0,
        width,
        height: 24,
    }
}

/// The tab as the engine sends it: one pane, or `LEFT | RIGHT` at `ratio`.
fn session(right: Option<f32>, zoomed: bool) -> SessionSnapshotPayload {
    let mut payload = tab_order_payload(CHECKOUT, &[TAB], &[TAB], TAB);
    if let Some(ratio) = right {
        let layout = &mut payload.layouts[0];
        let first = (80.0 * ratio).round() as u16;
        layout.panes = vec![
            SessionLayoutPanePayload {
                pane_id: LEFT.to_owned(),
                rect: rect(0, first),
            },
            SessionLayoutPanePayload {
                pane_id: RIGHT.to_owned(),
                rect: rect(first, 80 - first),
            },
        ];
        layout.splits = vec![SessionLayoutSplitPayload {
            direction: crate::model::PaneLayoutDirection::Right,
            ratio,
            rect: rect(0, 80),
        }];
        payload.panes.push(SessionPanePayload {
            start_claim: None,
            terminal_id: None,
            failed_terminal_id: None,
            conversation_kept: false,
            foreground_process: None,
            no_agent: None,
            pane_id: RIGHT.to_owned(),
            tokens: Default::default(),
            cwd: Some(CHECKOUT.to_owned()),
            label: None,
            terminal_title: None,
        });
    }
    payload.layouts[0].zoomed = zoomed;
    payload
}

fn fake_engine() -> Fake {
    FakeEngine::start(|method, _| match method {
        "split_pane" | "split_pane_at" => reply(CREATED.to_owned()),
        // The answers reach the runtime only when a test hands them over, so
        // the answer here only has to be the call's own.
        "toggle_zoom" | "resize_pane" => reply(true),
        other => refused("unsupported", &format!("fixture has no {other}")),
    })
}

/// A runtime on `payload` with a control session open on every pane, and
/// the terminal controls it sends from then on.
fn runtime_on(fake: &Fake, payload: SessionSnapshotPayload) -> (Runtime, Arc<RecordedTerminals>) {
    let (mut runtime, _) = tab_order_runtime(CHECKOUT);
    let terminals = record_terminals(&mut runtime);
    runtime.live = Some(fake.live());
    let panes = payload
        .layouts
        .iter()
        .flat_map(|layout| layout.panes.iter().map(|pane| pane.pane_id.clone()))
        .collect::<Vec<_>>();
    // Each pane's view has reported its size before the session arrives,
    // so the attach the session asks for does not wait for one.
    for pane in &panes {
        runtime.terminal_sizes.insert(pane.clone(), (24, 40));
    }
    runtime.ingest_session(Ok(payload));
    // The tab is on screen, so its panes stay attached.
    runtime
        .recent_visible_tabs
        .insert(0, "w-order:t1".to_owned());
    for pane in panes {
        report_terminal(&mut runtime, &pane, terminal_state("controlling", 1));
    }
    runtime.take_republish_request();
    terminals.take();
    (runtime, terminals)
}

fn dispatch(runtime: &mut Runtime, kind: &str, payload: serde_json::Value) {
    runtime.dispatch_json(
        &serde_json::to_vec(&serde_json::json!({
            "schema_version": SCHEMA_VERSION, "kind": kind, "payload": payload
        }))
        .unwrap(),
    );
}

fn zoom(runtime: &mut Runtime, pane: &str) {
    dispatch(runtime, "toggle_zoom", serde_json::json!({"pane_id": pane}));
}

fn drawn(runtime: &Runtime) -> PaneLayoutSnapshot {
    runtime
        .snapshot()
        .pane_layouts
        .iter()
        .find(|layout| layout.tab_id == TAB)
        .cloned()
        .expect("the tab is drawn")
}

/// The PTY sizes the pane's node was asked to settle, in order.
fn resizes(terminals: &RecordedTerminals, pane: &str) -> Vec<(u16, u16)> {
    terminals
        .take()
        .into_iter()
        .filter_map(|control| match control {
            TerminalControl::Resize { pane: p, size, .. } if p == pane => {
                Some((size.rows, size.cols))
            }
            _ => None,
        })
        .collect()
}

fn sent(fake: &Fake, method: &str) -> usize {
    fake.methods()
        .iter()
        .filter(|sent| **sent == method)
        .count()
}

fn answer(
    runtime: &mut Runtime,
    action: PaneControlAction,
    outcome: Result<PaneControlOutcome, String>,
) {
    runtime.ingest_pane_control_result(action, outcome, 5);
}

fn accepted() -> Result<PaneControlOutcome, String> {
    Ok(PaneControlOutcome::Acknowledged {
        created_pane_id: None,
    })
}

fn zoom_action(pane: &str) -> PaneControlAction {
    PaneControlAction::ToggleZoom {
        pane_id: pane.to_owned(),
    }
}

/// B8, D-06: a zoom's record counts the first frame after the resize its
/// drawing sent, so the node is asked for that frame with the resize and
/// not when the engine accepts or applies the zoom; frames before the resize ask
/// nothing and end nothing.
#[test]
fn a_zooms_frame_watch_starts_with_its_resize_and_ends_with_the_frame_after_it() {
    let fake = fake_engine();
    let (mut runtime, terminals) = runtime_on(&fake, session(Some(0.5), false));
    let watches = |terminals: &RecordedTerminals| {
        terminals
            .take()
            .into_iter()
            .filter(
                |control| matches!(control, TerminalControl::WatchFrame { pane } if pane == LEFT),
            )
            .count()
    };
    let shown = |runtime: &mut Runtime| {
        runtime.ingest_terminal_reports(vec![TerminalReport::FrameShown {
            pane: LEFT.to_owned(),
            at_unix_ms: crate::runtime::unix_milliseconds(),
        }]);
    };
    zoom(&mut runtime, LEFT);
    fake.wait_for_calls(1, Duration::from_secs(5));
    answer(&mut runtime, zoom_action(LEFT), accepted());
    for _ in 0..3 {
        shown(&mut runtime);
    }
    assert_eq!(
        watches(&terminals),
        0,
        "neither the request, the answer nor a frame before the resize asks for a watch"
    );
    // A resize of the pane before its drawing was read is another change's.
    dispatch(
        &mut runtime,
        "terminal_resize",
        serde_json::json!({"pane_id": LEFT, "rows": 26, "cols": 44}),
    );
    assert_eq!(
        watches(&terminals),
        0,
        "a resize before the drawing asks nothing"
    );
    // The drawn snapshot is read for the browser, which fits and reports.
    runtime.ingest_session(Ok(session(Some(0.5), false)));
    runtime.snapshot_delta_payload(0);
    dispatch(
        &mut runtime,
        "terminal_resize",
        serde_json::json!({"pane_id": LEFT, "rows": 30, "cols": 80}),
    );
    assert_eq!(watches(&terminals), 1, "watched once the resize went out");
    shown(&mut runtime);
    runtime.ingest_session(Ok(session(Some(0.5), true)));
    assert_eq!(watches(&terminals), 0, "Herdr's layout asks for no watch");
    // The snapshot carrying the engine's layout is read for the browser.
    let (_, records) = crate::diagnostics::capture(|| {
        runtime.snapshot_delta_payload(0);
    });
    let timing = records
        .iter()
        .map(ToString::to_string)
        .find(|record| record.contains("pane_op.timing"))
        .expect("the record closed once the layout was applied and read");
    assert!(
        timing.contains("\"first_frame_ms\""),
        "the frame after the resize is its first frame: {timing}"
    );
}

/// B1, B5, B7: a zoom is drawn at the request and the grid its view then
/// reports reaches the PTY at once; the engine confirming the same layout moves
/// nothing, and a layout drawn differently makes the view report once more,
/// which goes out once.
#[test]
fn a_zoom_sends_its_pty_size_at_the_drawing_and_nothing_more_when_the_engine_confirms_the_same_layout()
 {
    let fake = fake_engine();
    let (mut runtime, terminals) = runtime_on(&fake, session(Some(0.5), false));
    zoom(&mut runtime, LEFT);
    assert!(
        runtime.take_drawn_republish_request(),
        "the zoom asks to be drawn"
    );
    runtime.ingest_session(Ok(session(Some(0.5), false)));
    assert!(drawn(&runtime).zoomed);

    dispatch(
        &mut runtime,
        "terminal_resize",
        serde_json::json!({"pane_id": LEFT, "rows": 30, "cols": 80}),
    );
    assert_eq!(
        resizes(&terminals, LEFT),
        [(30, 80)],
        "the PTY follows the drawing before Herdr answers"
    );

    fake.wait_for_calls(1, Duration::from_secs(5));
    answer(&mut runtime, zoom_action(LEFT), accepted());
    runtime.ingest_session(Ok(session(Some(0.5), true)));
    assert!(
        runtime.pane_operations.is_empty(),
        "Herdr's layout confirmed it"
    );
    assert!(drawn(&runtime).zoomed);
    assert_eq!(
        resizes(&terminals, LEFT),
        [],
        "the same layout confirmed sends nothing"
    );

    // The engine laid the tab out differently: the view reports the grid of the
    // rectangle it was given, once.
    dispatch(
        &mut runtime,
        "terminal_resize",
        serde_json::json!({"pane_id": LEFT, "rows": 30, "cols": 76}),
    );
    assert_eq!(resizes(&terminals, LEFT), [(30, 76)]);
}

/// A view reporting the size its pane already runs at sends its node
/// nothing (a device's link carries no line for it); a new size goes out
/// once.
#[test]
fn a_view_reporting_the_size_its_pane_runs_at_sends_no_resize() {
    let fake = fake_engine();
    let (mut runtime, terminals) = runtime_on(&fake, session(None, false));
    let report = |runtime: &mut Runtime, rows: u16| {
        dispatch(
            runtime,
            "terminal_resize",
            serde_json::json!({"pane_id": LEFT, "rows": rows, "cols": 40}),
        );
    };
    report(&mut runtime, 24);
    assert_eq!(resizes(&terminals, LEFT), []);
    report(&mut runtime, 30);
    report(&mut runtime, 30);
    assert_eq!(resizes(&terminals, LEFT), [(30, 40)]);
}

/// The window drew `pane` with cells of 8 px, 8 px in from either side of
/// its pane, in a canvas `canvas` px wide: what the pane floor judges the tab
/// by (`runtime::pane_floor`). A pane needs 18 * 8 + 2 * 8 = 160 px.
fn measured(runtime: &mut Runtime, pane: &str, canvas: f64) {
    measured_at(runtime, pane, canvas, 8.0);
}

/// The same, the pane's own cell `cell` px wide, measured at the pane's
/// text scale and the terminal font the core has now.
fn measured_at(runtime: &mut Runtime, pane: &str, canvas: f64, cell: f64) {
    let scale = runtime
        .snapshot
        .ui_state
        .pane_text_scales
        .get(pane)
        .copied()
        .unwrap_or(crate::model::DEFAULT_PANE_TEXT_SCALE);
    measured_at_scale(runtime, pane, canvas, cell, f64::from(scale));
}

/// The same, measured at the text scale `scale`.
fn measured_at_scale(runtime: &mut Runtime, pane: &str, canvas: f64, cell: f64, scale: f64) {
    runtime.ui_attached = true;
    let font_size = runtime.snapshot.ui_state.terminal_font_size;
    let font_family = runtime.snapshot.ui_state.terminal_font_family.clone();
    assert!(
        runtime.shown_agent_tabs().contains(&TAB.to_owned()),
        "the fixture's tab is on screen"
    );
    dispatch(
        runtime,
        "terminal_resize",
        serde_json::json!({"pane_id": pane, "rows": 24, "cols": 40, "floor": {
            "cell_px": cell, "canvas_px": canvas, "inset_px": 8.0, "base_cell_px": 8.0,
            "scale": scale, "font_size": font_size, "font_family": font_family,
        }}),
    );
}

/// The window draws `pane` where it cannot measure it, as a pair view does:
/// a grid with no measure.
fn drawn_unmeasured(runtime: &mut Runtime, pane: &str) {
    runtime.ui_attached = true;
    dispatch(
        runtime,
        "terminal_resize",
        serde_json::json!({"pane_id": pane, "rows": 24, "cols": 40, "floor": null}),
    );
}

/// Splits `LEFT`, the tab's focused pane, toward `direction`: the error the
/// request ended with, if any.
fn split_of(runtime: &mut Runtime, direction: &str) -> Option<String> {
    runtime.snapshot.status.last_error = None;
    dispatch(
        runtime,
        "create_pane",
        serde_json::json!({"tab_id": TAB, "cwd": CHECKOUT, "command": null, "direction": direction}),
    );
    runtime
        .snapshot()
        .status
        .last_error
        .as_ref()
        .map(|error| error.kind.clone())
}

/// A split right that would leave a half under the pane floor, inset and
/// whole cells counted, is refused with its reason before the engine is
/// asked; a split down of the same pane goes on (`docs/UI_BEHAVIOR.md`, The
/// pane floor). The terminal menu reads the same answer from the snapshot.
#[test]
fn a_split_right_under_the_pane_floor_is_refused_and_a_split_down_is_not() {
    let fake = fake_engine();
    let (mut runtime, _terminals) = runtime_on(&fake, session(None, false));
    // Two halves of 159.5 px hold 17 columns each.
    measured(&mut runtime, LEFT, 319.0);
    runtime.snapshot_delta_payload(0);
    assert_eq!(
        runtime.snapshot.pane_floor.split_right.get(LEFT),
        Some(&crate::model::PaneFloorRefusal::TooNarrow)
    );
    assert_eq!(
        split_of(&mut runtime, "right").as_deref(),
        Some("pane.too_narrow")
    );
    assert!(runtime.pane_operations.is_empty(), "nothing was queued");
    assert_ne!(
        split_of(&mut runtime, "down").as_deref(),
        Some("pane.too_narrow")
    );
    fake.wait_for_calls(1, Duration::from_secs(5));
    assert_eq!(sent(&fake, "split_pane"), 1, "the split down went");
}

/// The least pane that splits right holds two floors and two insets.
#[test]
fn a_pane_wide_enough_for_two_floors_splits_right() {
    let fake = fake_engine();
    let (mut runtime, _terminals) = runtime_on(&fake, session(None, false));
    measured(&mut runtime, LEFT, 320.0);
    runtime.snapshot_delta_payload(0);
    assert!(runtime.snapshot.pane_floor.split_right.is_empty());
    assert_eq!(
        runtime.snapshot.pane_floor.min_width_px.get(TAB),
        Some(&160.0),
        "one pane needs one floor beside the desk"
    );
    assert_eq!(split_of(&mut runtime, "right"), None);
    fake.wait_for_calls(1, Duration::from_secs(5));
    assert_eq!(sent(&fake, "split_pane"), 1);
}

/// R8: a cell measured at another text scale or terminal font than the
/// core's now is stale: a split right waits for the window to measure again,
/// a measure of the old scale arriving after the change (a fit before the
/// page took the new scale, or hided handing a pane to another screen) is not
/// taken, and the measure at the new scale is judged at its own cell.
#[test]
fn a_split_after_a_text_scale_change_waits_for_a_measure_at_the_new_scale() {
    let fake = fake_engine();
    let (mut runtime, _terminals) = runtime_on(&fake, session(None, false));
    measured(&mut runtime, LEFT, 320.0);
    assert_eq!(runtime.split_right_floor(LEFT), Ok(()));
    dispatch(
        &mut runtime,
        "pane_text_scale",
        serde_json::json!({"pane_id": LEFT, "direction": "in"}),
    );
    let stale = Err(crate::model::PaneFloorRefusal::Unmeasured);
    assert_eq!(runtime.split_right_floor(LEFT), stale, "measured at 1.0");
    measured_at_scale(&mut runtime, LEFT, 320.0, 8.0, 1.0);
    assert_eq!(
        runtime.split_right_floor(LEFT),
        stale,
        "an old scale's measure arriving late is not taken"
    );
    // The window fits the larger text and reports its cell at the new scale.
    measured_at(&mut runtime, LEFT, 320.0, 9.0);
    assert_eq!(
        runtime.split_right_floor(LEFT),
        Err(crate::model::PaneFloorRefusal::TooNarrow),
        "a half of 160 px holds 16 cells of 9 px"
    );
    // Back at the default scale, the 1.0 measure is current again, as is the
    // tab's cell for a pane with no measure of its own.
    dispatch(
        &mut runtime,
        "pane_text_scale",
        serde_json::json!({"pane_id": LEFT, "direction": "reset"}),
    );
    measured_at_scale(&mut runtime, LEFT, 320.0, 8.0, 1.0);
    assert_eq!(runtime.split_right_floor(LEFT), Ok(()));
    // A new terminal font makes every measure stale.
    let larger = super::appearance::ui_state_update(
        &runtime,
        serde_json::json!({"terminal_font_size": 15.0}),
    );
    assert!(runtime.dispatch_json(&larger));
    assert_eq!(runtime.split_right_floor(LEFT), stale);
    // R9: the window's measure at the new size, sent though the pane's own
    // size rounds the same (`applyTerminalFontSize`), judges the split again.
    measured(&mut runtime, LEFT, 320.0);
    assert_eq!(runtime.split_right_floor(LEFT), Ok(()));
}

/// A tab a window draws but has not measured is not judged as wide: its
/// split right waits for the window's report, refused as `unmeasured`, as
/// is one whose pane has a text scale of its own and no cell reported. A
/// tab the window has not drawn and a core no window draws judge nothing,
/// since nothing is drawn under the floor there (`docs/INSTALL.md`, What
/// each system supports).
#[test]
fn a_drawn_tab_not_measured_yet_refuses_a_split_right_and_an_undrawn_one_splits() {
    let fake = fake_engine();
    let (mut runtime, _terminals) = runtime_on(&fake, session(Some(0.5), false));
    // The front checkout's tab with a window attached, drawn by none: the
    // window shows Home, or has not shown the tab since it attached.
    runtime.ui_attached = true;
    assert!(runtime.shown_agent_tabs().contains(&TAB.to_owned()));
    assert_eq!(runtime.split_right_floor(LEFT), Ok(()));
    // The window draws RIGHT where it cannot measure it: the tab is drawn.
    drawn_unmeasured(&mut runtime, RIGHT);
    assert_eq!(
        split_of(&mut runtime, "right").as_deref(),
        Some("pane.unmeasured")
    );
    // The window measured LEFT only; RIGHT draws at a scale of its own.
    measured(&mut runtime, LEFT, 1000.0);
    runtime
        .snapshot
        .ui_state
        .pane_text_scales
        .insert(RIGHT.to_owned(), 1.5);
    assert_eq!(
        split_of(&mut runtime, "right").as_deref(),
        Some("pane.unmeasured"),
        "a scaled pane's cell is not the tab's"
    );
    // At no scale of its own RIGHT draws at the tab's cell, and LEFT splits.
    runtime.snapshot.ui_state.pane_text_scales.clear();
    assert_eq!(runtime.split_right_floor(LEFT), Ok(()));
    // A core no window draws splits as it always did.
    runtime.ui_attached = false;
    assert_eq!(split_of(&mut runtime, "right"), None);
    fake.wait_for_calls(1, Duration::from_secs(5));
    assert_eq!(sent(&fake, "split_pane"), 1);
}

/// A split right in a tab no window has drawn goes to the engine with a
/// window attached, as on a core with none: a project opened from the
/// command line is the front checkout's tab while the window still shows
/// Home, and nothing of it is drawn under the floor.
#[test]
fn a_tab_the_window_has_not_drawn_splits_right_with_a_window_attached() {
    let fake = fake_engine();
    let (mut runtime, _terminals) = runtime_on(&fake, session(None, false));
    runtime.ui_attached = true;
    assert!(runtime.shown_agent_tabs().contains(&TAB.to_owned()));
    assert_eq!(split_of(&mut runtime, "right"), None);
    fake.wait_for_calls(1, Duration::from_secs(5));
    assert_eq!(sent(&fake, "split_pane"), 1);
}

/// R4: a second split right asked while the first is in flight is judged
/// again when its turn comes, on the tab the first left: at the request the
/// pane splits, after the first it would be a quarter of the tab.
#[test]
fn a_split_right_queued_behind_another_is_judged_on_the_tab_the_first_left() {
    let fake = fake_engine();
    let (mut runtime, _terminals) = runtime_on(&fake, session(None, false));
    measured(&mut runtime, LEFT, 600.0);
    assert_eq!(split_of(&mut runtime, "right"), None);
    assert_eq!(split_of(&mut runtime, "right"), None, "queued");
    fake.wait_for_calls(1, Duration::from_secs(5));
    assert_eq!(runtime.pane_operations.len(), 2);
    let split = PaneControlAction::Split {
        pane_id: LEFT.to_owned(),
        direction: PaneSplitDirection::Right,
        cwd: Some(CHECKOUT.to_owned()),
    };
    answer(
        &mut runtime,
        split,
        Ok(PaneControlOutcome::Acknowledged {
            created_pane_id: Some(CREATED.to_owned()),
        }),
    );
    runtime.snapshot.status.last_error = None;
    runtime.ingest_session(Ok(split_by_engine(0.5)));
    assert_eq!(
        runtime
            .snapshot
            .status
            .last_error
            .as_ref()
            .map(|error| error.kind.as_str()),
        Some("pane.too_narrow"),
        "a quarter of 600 px holds 16 columns"
    );
    assert!(runtime.pane_operations.is_empty());
    assert_eq!(sent(&fake, "split_pane"), 1, "the second was never sent");
}

/// R4 for a split made outside the line: a turn whose split the engine has
/// answered but whose layout has not arrived still holds the line, so the
/// split behind it is judged on the tab with the new pane.
#[test]
fn a_split_beside_holds_the_line_until_its_layout_arrives() {
    let fake = fake_engine();
    let (mut runtime, _terminals) = runtime_on(&fake, session(None, false));
    measured(&mut runtime, LEFT, 600.0);
    let (turn, ready) = runtime
        .queue_beside_turn(LEFT)
        .expect("the pane splits")
        .expect("a pane of a local tab waits in its line");
    assert_eq!(ready.try_recv(), Ok(Ok(turn.clone())), "the line was free");
    assert_eq!(
        split_of(&mut runtime, "right"),
        None,
        "queued behind the turn"
    );
    runtime.end_beside_turn(&turn, Some((LEFT, CREATED)));
    let phases = |runtime: &Runtime| {
        let mut phases = runtime
            .pane_operations
            .values()
            .map(|operation| operation.phase.clone())
            .collect::<Vec<_>>();
        phases.sort();
        phases
    };
    assert_eq!(
        phases(&runtime),
        ["awaiting_topology", "queued"],
        "the answered split holds the line until the engine lays it out"
    );
    runtime.snapshot.status.last_error = None;
    runtime.ingest_session(Ok(split_by_engine(0.5)));
    assert_eq!(
        runtime
            .snapshot
            .status
            .last_error
            .as_ref()
            .map(|error| error.kind.as_str()),
        Some("pane.too_narrow")
    );
    assert!(runtime.pane_operations.is_empty());
    assert_eq!(sent(&fake, "split_pane"), 0);
}

/// Every way out of a worker lets its turn go: a turn dropped without a
/// split, as a failed split drops it, sends the zoom waiting behind it.
#[test]
fn a_split_beside_that_fails_lets_the_line_go() {
    let fake = fake_engine();
    let (mut runtime, _terminals) = runtime_on(&fake, session(Some(0.5), false));
    runtime.ui_attached = false;
    let shared = Arc::new(Mutex::new(runtime));
    let turn = crate::runtime::BesideTurn::take(&Arc::downgrade(&shared), LEFT)
        .expect("the line is free and no window draws the tab");
    zoom(&mut shared.lock().unwrap(), LEFT);
    assert_eq!(
        shared
            .lock()
            .unwrap()
            .pane_operations
            .values()
            .filter(|operation| operation.phase == "queued")
            .count(),
        1,
        "the zoom waits behind the turn"
    );
    drop(turn);
    fake.wait_for_calls(1, Duration::from_secs(5));
    assert_eq!(sent(&fake, "toggle_zoom"), 1);
}

/// R4: a turn its worker holds past the deadline is not taken as ended. It
/// becomes unknown and still holds the line, what waited behind it is
/// dropped, a split asked after it waits too, a worker that has not split
/// yet finds its turn gone, and only the worker letting it go frees the tab.
#[test]
fn a_split_beside_past_its_deadline_holds_the_line_until_its_worker_ends() {
    let fake = fake_engine();
    let (mut runtime, _terminals) = runtime_on(&fake, session(None, false));
    runtime.ui_attached = false;
    let shared = Arc::new(Mutex::new(runtime));
    let turn = crate::runtime::BesideTurn::take(&Arc::downgrade(&shared), LEFT)
        .expect("the line is free and no window draws the tab");
    let queued = |runtime: &Runtime| {
        runtime
            .pane_operations
            .values()
            .filter(|operation| operation.phase == "queued")
            .count()
    };
    {
        let mut runtime = shared.lock().unwrap();
        assert_eq!(split_of(&mut runtime, "right"), None);
        assert_eq!(queued(&runtime), 1, "the split waits behind the turn");
        runtime.expire_pane_operations(crate::runtime::unix_milliseconds() + 31_000);
        assert_eq!(queued(&runtime), 0, "what waited behind it was dropped");
        assert_eq!(runtime.pane_operations.len(), 1, "the turn is kept");
        assert_eq!(split_of(&mut runtime, "right"), None);
        assert_eq!(queued(&runtime), 1, "a split asked after it waits too");
    }
    assert_eq!(
        turn.confirm(),
        Err(crate::runtime::BesideRefusal::Busy),
        "a worker that has not split yet does not split"
    );
    assert_eq!(sent(&fake, "split_pane"), 0);
    drop(turn);
    fake.wait_for_calls(1, Duration::from_secs(5));
    assert_eq!(sent(&fake, "split_pane"), 1, "the worker let it go");
}

/// A split beside a pane whose tab already has eight operations waiting is
/// refused as busy, the way every operation past the line's limit is.
#[test]
fn a_split_beside_a_full_line_is_refused_as_busy() {
    let fake = fake_engine();
    let (mut runtime, _terminals) = runtime_on(&fake, session(Some(0.5), false));
    runtime.ui_attached = false;
    for _ in 0..9 {
        zoom(&mut runtime, LEFT);
    }
    assert!(matches!(
        runtime.queue_beside_turn(LEFT),
        Err(crate::runtime::BesideRefusal::Busy)
    ));
}

/// R5: a sideways resize moves the divider only as far as every pane keeps
/// the floor, at the request and again at its turn, and a resize with nothing
/// left goes nowhere; a resize up or down is never judged.
#[test]
fn a_sideways_resize_stops_at_the_pane_floor() {
    let fake = fake_engine();
    let (mut runtime, _terminals) = runtime_on(&fake, session(Some(0.5), false));
    measured(&mut runtime, LEFT, 1000.0);
    let resize = |runtime: &mut Runtime, direction: &str, amount: f32| {
        dispatch(
            runtime,
            "resize_pane",
            serde_json::json!({"pane_id": LEFT, "direction": direction, "amount": amount}),
        );
    };
    resize(&mut runtime, "left", 0.4);
    runtime.ingest_session(Ok(session(Some(0.5), false)));
    let PaneLayoutNodeSnapshot::Split { ratio, .. } = drawn(&runtime).root else {
        panic!("the tab is split");
    };
    // LEFT keeps 160 px of 1000: the drawn ratio stops at 0.16.
    let columns = ((f64::from(ratio) * 1000.0 - 16.0) / 8.0).floor();
    assert!(columns >= 18.0 && ratio < 0.17, "{ratio}");
    // A drag further left while the first is in flight has nothing left.
    resize(&mut runtime, "left", 0.2);
    assert_eq!(runtime.pane_operations.len(), 1, "nothing more was queued");
    assert!(diagnostic_messages(&runtime, "pane.operation.queue_full").is_empty());
}

/// B11, grid-ahead-of-herdr B3: a split is drawn when the engine names the new
/// pane: the pane split in half with the new one second, a row the canvas
/// can draw it from, a terminal entry that attaches at its own view's size,
/// and the grid the split pane's view reports for its half goes out at once.
#[test]
fn a_split_is_drawn_with_the_pane_the_engine_named_before_its_layout_arrives() {
    let fake = fake_engine();
    let (mut runtime, terminals) = runtime_on(&fake, session(None, false));
    measured(&mut runtime, LEFT, 1280.0);
    let split = PaneControlAction::Split {
        pane_id: LEFT.to_owned(),
        direction: PaneSplitDirection::Right,
        cwd: Some(CHECKOUT.to_owned()),
    };
    dispatch(
        &mut runtime,
        "create_pane",
        serde_json::json!({"tab_id": TAB, "cwd": CHECKOUT, "command": null, "direction": "right"}),
    );
    assert!(
        !runtime.take_republish_request(),
        "nothing is drawn before the answer"
    );

    answer(
        &mut runtime,
        split,
        Ok(PaneControlOutcome::Acknowledged {
            created_pane_id: Some(CREATED.to_owned()),
        }),
    );
    assert!(runtime.take_drawn_republish_request());
    // The coordinator's republish carries the session the engine last sent.
    runtime.ingest_session(Ok(session(None, false)));
    let layout = drawn(&runtime);
    assert_eq!(
        layout.root,
        PaneLayoutNodeSnapshot::Split {
            direction: crate::model::PaneLayoutDirection::Right,
            ratio: 0.5,
            first: Box::new(PaneLayoutNodeSnapshot::Pane {
                pane_id: LEFT.to_owned()
            }),
            second: Box::new(PaneLayoutNodeSnapshot::Pane {
                pane_id: CREATED.to_owned()
            }),
        }
    );
    let rows = runtime
        .snapshot()
        .navigator
        .workspaces
        .iter()
        .flat_map(|workspace| &workspace.checkouts)
        .flat_map(|checkout| &checkout.tabs)
        .filter(|tab| tab.id.as_deref() == Some(TAB))
        .flat_map(|tab| tab.panes.iter().map(|pane| pane.id.clone()))
        .collect::<Vec<_>>();
    assert!(rows.contains(&CREATED.to_owned()), "{rows:?}");
    assert!(
        runtime
            .snapshot()
            .terminal
            .panes
            .iter()
            .any(|row| row.pane_id == CREATED)
    );
    dispatch(
        &mut runtime,
        "terminal_resize",
        serde_json::json!({"pane_id": LEFT, "rows": 24, "cols": 20}),
    );
    assert_eq!(
        resizes(&terminals, LEFT),
        [(24, 20)],
        "the split pane's grid shrinks to its half before Herdr's layout"
    );
}

/// The tab as an engine lays it out once it holds the split of `LEFT`:
/// `LEFT | CREATED` at `ratio`, the new pane focused.
fn split_by_engine(ratio: f32) -> SessionSnapshotPayload {
    let mut payload = session(Some(ratio), false);
    let layout = &mut payload.layouts[0];
    for pane in &mut layout.panes {
        if pane.pane_id == RIGHT {
            pane.pane_id = CREATED.to_owned();
        }
    }
    layout.focused_pane_id = CREATED.to_owned();
    for pane in &mut payload.panes {
        if pane.pane_id == RIGHT {
            pane.pane_id = CREATED.to_owned();
        }
    }
    payload
}

/// The core's own engine answers a split once its layout holds the new pane,
/// so the publish that confirms the split can be the first one after the
/// answer: `ratio` is the layout that publish reads, and the answer to the
/// split is handed over before it, as the engine's worker returns first.
fn split_confirmed_by_the_first_publish(ratio: f32) -> Vec<serde_json::Value> {
    let fake = fake_engine();
    let (mut runtime, _) = runtime_on(&fake, session(None, false));
    measured(&mut runtime, LEFT, 1280.0);
    dispatch(
        &mut runtime,
        "create_pane",
        serde_json::json!({"tab_id": TAB, "cwd": CHECKOUT, "command": null, "direction": "right"}),
    );
    let split = PaneControlAction::Split {
        pane_id: LEFT.to_owned(),
        direction: PaneSplitDirection::Right,
        cwd: Some(CHECKOUT.to_owned()),
    };
    let ((), records) = crate::diagnostics::capture(|| {
        answer(
            &mut runtime,
            split,
            Ok(PaneControlOutcome::Acknowledged {
                created_pane_id: Some(CREATED.to_owned()),
            }),
        );
        runtime.ingest_session(Ok(split_by_engine(ratio)));
    });
    assert!(
        drawn(&runtime).pane_ids().contains(&CREATED),
        "the split is on screen from the publish that confirmed it"
    );
    records
        .into_iter()
        .filter(|record| record["kind"] == "pane.prediction_mismatch")
        .collect()
}

/// One keyboard owner: a split gives its new pane the keyboard at the split's
/// answer, as the engine focuses it, so the keyboard is there whether the
/// engine's layout naming it arrives after the answer or a frame from before
/// the split arrives first.
#[test]
fn a_split_gives_its_new_pane_the_keyboard_at_its_answer() {
    let fake = fake_engine();
    let (mut runtime, _) = runtime_on(&fake, session(None, false));
    measured(&mut runtime, LEFT, 1280.0);
    assert_eq!(runtime.snapshot().focused.pane_id.as_deref(), Some(LEFT));
    dispatch(
        &mut runtime,
        "create_pane",
        serde_json::json!({"tab_id": TAB, "cwd": CHECKOUT, "command": null, "direction": "right"}),
    );
    answer(
        &mut runtime,
        PaneControlAction::Split {
            pane_id: LEFT.to_owned(),
            direction: PaneSplitDirection::Right,
            cwd: Some(CHECKOUT.to_owned()),
        },
        Ok(PaneControlOutcome::Acknowledged {
            created_pane_id: Some(CREATED.to_owned()),
        }),
    );
    assert_eq!(runtime.snapshot().focused.pane_id.as_deref(), Some(CREATED));

    runtime.ingest_session(Ok(session(None, false)));
    assert_eq!(
        runtime.snapshot().focused.pane_id.as_deref(),
        Some(CREATED),
        "a frame from before the split takes nothing back"
    );
    runtime.ingest_session(Ok(split_by_engine(0.5)));
    assert_eq!(runtime.snapshot().focused.pane_id.as_deref(), Some(CREATED));
    assert_eq!(
        runtime.snapshot().terminal.pane_id.as_deref(),
        Some(CREATED)
    );
}

/// hide-private#484: an engine whose layout already holds the split when the
/// publish after its answer reads it confirms what the prediction draws, so
/// nothing is reported, where the comparison with the screen from before the
/// split reported every split on the core's own engine.
#[test]
fn a_split_confirmed_by_the_first_publish_after_its_answer_matches_its_prediction() {
    let mismatches = split_confirmed_by_the_first_publish(0.5);
    assert!(mismatches.is_empty(), "{mismatches:?}");
}

/// The same order still reports an engine whose layout differs from what the
/// prediction draws, with both shapes.
#[test]
fn a_split_the_engine_lays_out_otherwise_than_predicted_is_reported_in_the_same_order() {
    let mismatches = split_confirmed_by_the_first_publish(0.25);
    assert_eq!(mismatches.len(), 1, "{mismatches:?}");
    // The drawn shape is the prediction's, with the new pane in it, and only
    // the ratio differs from the engine's.
    assert_eq!(
        mismatches[0]["drawn_pane_ids"],
        mismatches[0]["confirmed_pane_ids"]
    );
    assert!(
        mismatches[0]["drawn_pane_ids"]
            .as_array()
            .is_some_and(|ids| ids.contains(&serde_json::json!(CREATED))),
        "{mismatches:?}"
    );
    assert_eq!(mismatches[0]["drawn_ratios"], serde_json::json!([0.5]));
    assert_eq!(mismatches[0]["confirmed_ratios"], serde_json::json!([0.25]));
}

/// B19: operations in one tab leave one at a time, in order, and the ninth
/// waiting is refused and logged.
#[test]
fn operations_in_one_tab_wait_their_turn_and_the_ninth_waiting_is_refused() {
    let fake = fake_engine();
    let (mut runtime, _) = runtime_on(&fake, session(Some(0.5), false));
    for _ in 0..10 {
        zoom(&mut runtime, LEFT);
    }
    fake.wait_for_calls(1, Duration::from_secs(5));
    assert_eq!(
        sent(&fake, "toggle_zoom"),
        1,
        "the rest wait for the first answer"
    );
    assert_eq!(
        diagnostic_messages(&runtime, "pane.operation.queue_full").len(),
        1,
        "one in flight and eight waiting; the tenth press is refused"
    );
    assert_eq!(runtime.pane_operations.len(), 9);

    // The line is drawn as it will end.
    runtime.ingest_session(Ok(session(Some(0.5), false)));
    assert!(drawn(&runtime).zoomed, "nine zooms in a row end zoomed");

    answer(&mut runtime, zoom_action(LEFT), accepted());
    runtime.ingest_session(Ok(session(Some(0.5), true)));
    fake.wait_for_calls(2, Duration::from_secs(5));
    assert_eq!(
        sent(&fake, "toggle_zoom"),
        2,
        "the next leaves once Herdr confirms"
    );
}

/// B19: the operation sent after one engine confirmed waits for its own
/// layout; the layout that confirmed the one ahead of it is not its answer.
#[test]
fn the_next_operation_in_a_line_waits_for_its_own_layout() {
    let fake = fake_engine();
    let (mut runtime, _) = runtime_on(&fake, session(Some(0.5), false));
    zoom(&mut runtime, LEFT);
    zoom(&mut runtime, LEFT);
    fake.wait_for_calls(1, Duration::from_secs(5));

    answer(&mut runtime, zoom_action(LEFT), accepted());
    runtime.ingest_session(Ok(session(Some(0.5), true)));
    fake.wait_for_calls(2, Duration::from_secs(5));
    answer(&mut runtime, zoom_action(LEFT), accepted());
    // The coordinator's republish carries the layout the engine last sent.
    runtime.ingest_session(Ok(session(Some(0.5), true)));
    let phases = runtime
        .pane_operations
        .values()
        .map(|operation| operation.phase.as_str())
        .collect::<Vec<_>>();
    assert_eq!(phases, ["awaiting_topology"], "the second is not confirmed");
    assert!(!drawn(&runtime).zoomed, "two zooms in a row end unzoomed");

    zoom(&mut runtime, LEFT);
    runtime.ingest_session(Ok(session(Some(0.5), true)));
    assert_eq!(
        sent(&fake, "toggle_zoom"),
        2,
        "the third waits for the second's layout"
    );

    runtime.ingest_session(Ok(session(Some(0.5), false)));
    fake.wait_for_calls(3, Duration::from_secs(5));
    assert_eq!(sent(&fake, "toggle_zoom"), 3);
}

/// B16, B19, grid-ahead-of-herdr B6: a refusal drops what waited behind it
/// and the tab is drawn as the engine confirmed it; the grid that followed the
/// drawing goes back with the drawing, as one more resize.
#[test]
fn a_refused_operation_drops_the_line_behind_it_and_draws_what_the_engine_confirmed() {
    let fake = fake_engine();
    let (mut runtime, terminals) = runtime_on(&fake, session(Some(0.5), false));
    zoom(&mut runtime, LEFT);
    dispatch(
        &mut runtime,
        "resize_pane",
        serde_json::json!({"pane_id": LEFT, "direction": "right", "amount": 0.1}),
    );
    runtime.ingest_session(Ok(session(Some(0.5), false)));
    assert!(drawn(&runtime).zoomed);
    dispatch(
        &mut runtime,
        "terminal_resize",
        serde_json::json!({"pane_id": LEFT, "rows": 30, "cols": 80}),
    );
    assert_eq!(resizes(&terminals, LEFT), [(30, 80)]);
    fake.wait_for_calls(1, Duration::from_secs(5));
    runtime.take_republish_request();

    answer(
        &mut runtime,
        zoom_action(LEFT),
        Err("pane is gone".to_owned()),
    );
    assert!(runtime.take_drawn_republish_request());
    runtime.ingest_session(Ok(session(Some(0.5), false)));
    let layout = drawn(&runtime);
    assert!(!layout.zoomed);
    assert!(matches!(
        layout.root,
        PaneLayoutNodeSnapshot::Split { ratio, .. } if ratio == 0.5
    ));
    // The view is back in its confirmed rectangle and reports that grid.
    dispatch(
        &mut runtime,
        "terminal_resize",
        serde_json::json!({"pane_id": LEFT, "rows": 24, "cols": 40}),
    );
    assert_eq!(
        resizes(&terminals, LEFT),
        [(24, 40)],
        "the grid returns with the drawing"
    );
    assert_eq!(
        sent(&fake, "resize_pane"),
        0,
        "the waiting resize was dropped"
    );
    assert_eq!(
        diagnostic_messages(&runtime, "pane.operation_failed").len(),
        1
    );
}

/// B14, D-12: the engine answering that a zoom changed nothing ends it there, and
/// the tab's next operation leaves at once.
#[test]
fn a_zoom_the_engine_says_changed_nothing_ends_and_the_next_operation_leaves() {
    let fake = fake_engine();
    // Two panes: the core sends no zoom for a tab's only pane.
    let (mut runtime, _) = runtime_on(&fake, session(Some(0.5), false));
    zoom(&mut runtime, LEFT);
    zoom(&mut runtime, LEFT);
    fake.wait_for_calls(1, Duration::from_secs(5));
    runtime.take_republish_request();
    answer(
        &mut runtime,
        zoom_action(LEFT),
        Ok(PaneControlOutcome::Unchanged),
    );
    assert!(runtime.take_drawn_republish_request());
    fake.wait_for_calls(2, Duration::from_secs(5));
    assert_eq!(sent(&fake, "toggle_zoom"), 2);
}

/// B17: an operation past its deadline draws what the engine confirmed, drops the
/// line behind it, and does not hold the tab's next operation.
#[test]
fn an_operation_past_its_deadline_draws_what_the_engine_confirmed_and_frees_the_tab() {
    let fake = fake_engine();
    let (mut runtime, _) = runtime_on(&fake, session(Some(0.5), false));
    zoom(&mut runtime, LEFT);
    zoom(&mut runtime, RIGHT);
    fake.wait_for_calls(1, Duration::from_secs(5));
    runtime.take_republish_request();
    let late = unix_milliseconds() + CLOSE_STAGE_TIMEOUT_MS + 1;
    runtime.tick_async_operations(late);
    assert!(runtime.take_drawn_republish_request());
    assert_eq!(
        runtime
            .pane_operations
            .values()
            .map(|operation| operation.phase.as_str())
            .collect::<Vec<_>>(),
        ["unknown"],
        "the zoom waiting behind it was dropped"
    );
    runtime.ingest_session(Ok(session(Some(0.5), false)));
    assert!(!drawn(&runtime).zoomed);

    zoom(&mut runtime, RIGHT);
    fake.wait_for_calls(2, Duration::from_secs(5));
    assert_eq!(
        sent(&fake, "toggle_zoom"),
        2,
        "an unknown result does not hold the line"
    );
}

/// B13, D-10: closing a pane while the tab's resize is with the engine waits its
/// turn, is drawn gone at once, and starts when the resize is confirmed.
#[test]
fn a_pane_close_waits_behind_a_resize_and_is_drawn_gone_at_once() {
    let fake = fake_engine();
    let (mut runtime, _) = runtime_on(&fake, session(Some(0.5), false));
    measured(&mut runtime, LEFT, 1280.0);
    dispatch(
        &mut runtime,
        "resize_pane",
        serde_json::json!({"pane_id": LEFT, "direction": "right", "amount": 0.1}),
    );
    fake.wait_for_calls(1, Duration::from_secs(5));
    runtime.snapshot.terminal.pane_id = Some(RIGHT.to_owned());
    runtime.snapshot.navigator.focused_checkout_id = runtime
        .snapshot
        .navigator
        .workspaces
        .iter()
        .flat_map(|workspace| workspace.checkouts.iter())
        .find(|checkout| {
            checkout
                .tabs
                .iter()
                .any(|tab| tab.panes.iter().any(|pane| pane.id == RIGHT))
        })
        .map(|checkout| checkout.id.clone());
    dispatch(
        &mut runtime,
        "close_pane",
        serde_json::json!({"pane_id": RIGHT, "confirmed": true}),
    );
    assert!(
        runtime.close_operations.is_empty(),
        "the close waits its turn"
    );
    assert_eq!(
        runtime.snapshot.terminal.pane_id.as_deref(),
        Some(LEFT),
        "the keyboard leaves a pane drawn gone"
    );
    runtime.ingest_session(Ok(session(Some(0.5), false)));
    assert_eq!(drawn(&runtime).pane_ids(), [LEFT]);
    assert_eq!(drawn(&runtime).focused_pane_id, LEFT);

    answer(
        &mut runtime,
        PaneControlAction::Resize {
            pane_id: LEFT.to_owned(),
            direction: PaneResizeDirection::Right,
            amount: 0.1,
        },
        accepted(),
    );
    runtime.ingest_session(Ok(session(Some(0.6), false)));
    assert!(
        runtime
            .close_operations
            .values()
            .any(|operation| operation.target_id == RIGHT),
        "the close started once the resize was confirmed"
    );
    assert_eq!(drawn(&runtime).pane_ids(), [LEFT], "still drawn gone");
}

/// D-07: a pane closed beside another, with nothing ahead of it in the tab's
/// line, is drawn gone without the room between publishes.
#[test]
fn a_pane_closed_beside_another_asks_to_be_drawn_gone_at_once() {
    let fake = fake_engine();
    let (mut runtime, _) = runtime_on(&fake, session(Some(0.5), false));
    dispatch(
        &mut runtime,
        "close_pane",
        serde_json::json!({"pane_id": RIGHT, "confirmed": true}),
    );
    assert_eq!(runtime.close_operations.len(), 1, "the close started");
    assert!(runtime.take_drawn_republish_request());
    runtime.ingest_session(Ok(session(Some(0.5), false)));
    assert_eq!(drawn(&runtime).pane_ids(), [LEFT]);
}

/// D-09: a zoom whose result is unknown is taken back at once, as a refused
/// one is.
#[test]
fn an_operation_with_an_unknown_result_is_taken_back_at_once() {
    let fake = fake_engine();
    let (mut runtime, _) = runtime_on(&fake, session(Some(0.5), false));
    zoom(&mut runtime, LEFT);
    fake.wait_for_calls(1, Duration::from_secs(5));
    let id = runtime.pane_operations.keys().next().unwrap().clone();
    runtime.take_republish_request();
    runtime.mark_pane_operation_unknown(&id, "no answer".to_owned());
    assert!(runtime.take_drawn_republish_request());
}

/// D-10: a close refused when its turn comes puts back the pane it had drawn
/// gone, at once.
#[test]
fn a_close_refused_at_its_turn_is_taken_back_at_once() {
    let fake = fake_engine();
    let (mut runtime, _) = runtime_on(&fake, session(Some(0.5), false));
    zoom(&mut runtime, LEFT);
    fake.wait_for_calls(1, Duration::from_secs(5));
    dispatch(
        &mut runtime,
        "close_pane",
        serde_json::json!({"pane_id": RIGHT, "confirmed": true}),
    );
    assert!(
        runtime.close_operations.is_empty(),
        "the close waits its turn"
    );
    answer(&mut runtime, zoom_action(LEFT), accepted());
    // The engine's connection is gone when the turn comes.
    runtime.live = None;
    runtime.take_republish_request();
    runtime.ingest_session(Ok(session(Some(0.5), true)));
    assert!(
        runtime.pane_operations.is_empty() && runtime.close_operations.is_empty(),
        "the close was refused at its turn"
    );
    assert!(runtime.take_drawn_republish_request());
}

/// D-10: a pane drawn alone because a close ahead took its sibling is still
/// one of two panes in the engine's tab, so ⌘W on it waits its turn in the line
/// rather than meeting the close in progress, and stays drawn until it runs.
#[test]
fn closing_the_pane_left_drawn_alone_waits_behind_the_close_ahead() {
    let fake = fake_engine();
    let (mut runtime, _) = runtime_on(&fake, session(Some(0.5), false));
    measured(&mut runtime, LEFT, 1280.0);
    dispatch(
        &mut runtime,
        "resize_pane",
        serde_json::json!({"pane_id": LEFT, "direction": "right", "amount": 0.1}),
    );
    fake.wait_for_calls(1, Duration::from_secs(5));
    dispatch(
        &mut runtime,
        "close_pane",
        serde_json::json!({"pane_id": RIGHT, "confirmed": true}),
    );
    runtime.ingest_session(Ok(session(Some(0.5), false)));
    assert_eq!(drawn(&runtime).pane_ids(), [LEFT]);

    dispatch(
        &mut runtime,
        "close_pane",
        serde_json::json!({"pane_id": LEFT, "confirmed": true}),
    );
    let queued_closes = |runtime: &Runtime| {
        let mut closes = runtime
            .pane_operations
            .values()
            .filter(|operation| operation.phase == "queued")
            .filter_map(|operation| match &operation.request {
                super::super::operations::GeometryRequest::Close { pane_id, .. } => {
                    Some(pane_id.clone())
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        closes.sort();
        closes
    };
    assert_eq!(
        queued_closes(&runtime),
        [RIGHT, LEFT],
        "both wait, sorted by id"
    );
    assert!(
        runtime.snapshot().recent_closed.notices.is_empty(),
        "no close was refused"
    );
    runtime.ingest_session(Ok(session(Some(0.5), false)));
    assert_eq!(
        drawn(&runtime).pane_ids(),
        [LEFT],
        "the tab's last pane stays drawn until its close runs"
    );

    answer(
        &mut runtime,
        PaneControlAction::Resize {
            pane_id: LEFT.to_owned(),
            direction: PaneResizeDirection::Right,
            amount: 0.1,
        },
        accepted(),
    );
    runtime.ingest_session(Ok(session(Some(0.6), false)));
    assert!(
        runtime
            .close_operations
            .values()
            .any(|operation| operation.target_id == RIGHT),
        "the close ahead started"
    );
    assert_eq!(
        queued_closes(&runtime),
        [LEFT],
        "the last pane's close waits for it"
    );

    // The engine removes the right pane: once that session is applied, the close
    // of the last pane starts from it, as a close of the tab's only pane,
    // and the same session read again does not cancel it.
    for operation in runtime.close_operations.values_mut() {
        operation.phase = "awaiting_topology".to_owned();
    }
    let (_, records) =
        crate::diagnostics::capture(|| runtime.ingest_session(Ok(session(None, false))));
    assert!(queued_closes(&runtime).is_empty());
    let last = runtime
        .close_operations
        .values()
        .find(|operation| operation.target_id == LEFT)
        .expect("the last pane's close started");
    assert_eq!(last.scope_pane_ids, [LEFT]);
    assert_eq!(last.leaving_tab(), Some(TAB));
    runtime.ingest_session(Ok(session(None, false)));
    assert!(
        runtime
            .close_operations
            .values()
            .any(|operation| operation.target_id == LEFT && operation.settling()),
        "the close was not canceled"
    );
    assert!(
        !records
            .iter()
            .any(|record| record.to_string().contains("close_canceled")),
        "{records:?}"
    );
}

/// B1, B4, D-05: a new tab is drawn from the engine's answer, as one pane with
/// the engine's ids in the requested checkout, and the engine's own layout replaces it
/// without the tab moving or the canvas changing; a tab the engine never lays out
/// is taken back at the stage bound.
#[test]
fn a_created_tab_is_drawn_at_its_answer_until_the_engine_lays_it_out() {
    let fake = fake_engine();
    let (mut runtime, _) = runtime_on(&fake, session(None, false));
    for checkout in runtime
        .snapshot
        .navigator
        .workspaces
        .iter_mut()
        .flat_map(|workspace| workspace.checkouts.iter_mut())
    {
        checkout.owner_workspace_id = Some("w-order".to_owned());
    }
    let created_tab = "w-order:t9";
    let created_pane = "w-order:t9:p";
    let create = RemoteControlAction::CreateTab {
        workspace_id: "w-order".to_owned(),
        cwd: CHECKOUT.to_owned(),
        label: "9".to_owned(),
        area_id: None,
        group_id: None,
        admission_id: Some(7),
    };
    runtime.complete_lane_tab(
        create.clone(),
        Ok(live::RemoteControlOutcome::Acknowledged {
            created_tab_id: Some(created_tab.to_owned()),
            created_pane_id: Some(created_pane.to_owned()),
        }),
        7,
    );
    assert!(
        runtime.take_drawn_republish_request(),
        "the answer asks to be drawn"
    );
    runtime.ingest_session(Ok(session(None, false)));
    let tab_panes = |runtime: &Runtime| {
        runtime
            .snapshot()
            .navigator
            .workspaces
            .iter()
            .flat_map(|workspace| &workspace.checkouts)
            .flat_map(|checkout| &checkout.tabs)
            .filter(|tab| tab.id.as_deref() == Some(created_tab))
            .flat_map(|tab| tab.panes.iter().map(|pane| pane.id.clone()))
            .collect::<Vec<_>>()
    };
    let drawn_tab = |runtime: &Runtime| {
        runtime
            .snapshot()
            .pane_layouts
            .iter()
            .find(|layout| layout.tab_id == created_tab)
            .cloned()
    };
    assert_eq!(tab_panes(&runtime), [created_pane]);
    let provisional = drawn_tab(&runtime).expect("the created tab is drawn");
    assert_eq!(provisional.pane_ids(), [created_pane]);
    assert_eq!(
        runtime.snapshot().terminal.pane_id.as_deref(),
        Some(created_pane)
    );

    let laid_out = tab_order_payload(
        CHECKOUT,
        &[TAB, created_tab],
        &[TAB, created_tab],
        created_tab,
    );
    runtime.ingest_session(Ok(laid_out));
    assert!(
        runtime.provisional_tabs.is_empty(),
        "Herdr's layout took over"
    );
    assert_eq!(drawn_tab(&runtime), Some(provisional));

    // A tab the engine acknowledged but never lays out is taken back.
    runtime.complete_lane_tab(
        create,
        Ok(live::RemoteControlOutcome::Acknowledged {
            created_tab_id: Some("w-order:t10".to_owned()),
            created_pane_id: Some("w-order:t10:p".to_owned()),
        }),
        7,
    );
    runtime.take_republish_request();
    runtime.tick_async_operations(unix_milliseconds() + CLOSE_STAGE_TIMEOUT_MS + 1);
    assert!(runtime.provisional_tabs.is_empty());
    assert!(
        runtime.take_drawn_republish_request(),
        "the taken-back tab is redrawn"
    );
}

use super::*;

/// A pane with a session, on its way to one, or failed and waiting for the
/// operator is not asked to attach again, so a repeated session update asks
/// its node for nothing twice; a pane with no size known yet is asked with
/// none, and its node waits for one.
#[test]
fn repeated_sync_updates_do_not_start_a_second_terminal_session() {
    assert!(crate::runtime::terminal::attach_allowed("idle"));
    assert!(crate::runtime::terminal::attach_allowed("released"));
    for state in [
        "starting",
        "controlling",
        "observing",
        "unavailable",
        "ended",
        "closing",
        "waiting_size",
    ] {
        assert!(!crate::runtime::terminal::attach_allowed(state), "{state}");
    }
    let mut runtime = runtime();
    let terminals = record_terminals(&mut runtime);
    assert!(runtime.request_terminal_control("w1:p1"));
    assert_eq!(
        terminals.take(),
        [TerminalControl::Attach {
            pane: "w1:p1".into(),
            size: None,
            manual: false
        }]
    );
    report_terminal(&mut runtime, "w1:p1", terminal_state("starting", 1));
    assert!(!runtime.request_terminal_control("w1:p1"));
    report_terminal(&mut runtime, "w1:p1", terminal_state("controlling", 1));
    assert!(!runtime.request_terminal_control("w1:p1"));
    assert!(terminals.attaches().is_empty());
}

/// A node's report for a pane no layout holds is dropped, unless it answers
/// an attach this core asked for: the core's own engine can make a pane's
/// session ready before the session read that lists the pane, and the node
/// does not report an unchanged state again, so a dropped answer would leave
/// the pane idle.
#[test]
fn the_answer_to_an_attach_the_core_asked_for_is_kept_before_a_layout_holds_the_pane() {
    let mut runtime = runtime();
    runtime.ingest_session(Ok(context_payload()));
    assert!(!runtime.snapshot.pane_layouts.is_empty());
    assert!(!report_terminal(
        &mut runtime,
        "w9:p1",
        terminal_state("controlling", 1)
    ));
    assert!(!runtime.terminal_states.contains_key("w9:p1"));
    assert!(runtime.request_terminal_control("w1:p9"));
    assert!(report_terminal(
        &mut runtime,
        "w1:p9",
        terminal_state("controlling", 2)
    ));
    assert_eq!(runtime.terminal_states["w1:p9"].state, "controlling");
    assert!(!runtime.request_terminal_control("w1:p9"));
}

/// with-hide/hide#4332: a machine's first pane is attached by its holder's
/// start before any layout is read. A session read from before the pane was
/// made lands between its node's two reports, and the core still asks for the
/// attach once a layout lists the pane.
#[test]
fn a_first_pane_reported_around_a_session_without_it_is_attached_once_listed() {
    let checkout_path = "/private/tmp/hide-first-pane";
    let (mut runtime, _) = live_tab_order_runtime(checkout_path);
    let terminals = record_terminals(&mut runtime);
    let tab = ["w-order:t1"];
    let before_it = serde_json::from_value(serde_json::json!({"agents": []})).unwrap();
    report_terminal(&mut runtime, "w-order:t1:p", terminal_state("starting", 1));
    runtime.ingest_session(Ok(before_it));
    report_terminal(
        &mut runtime,
        "w-order:t1:p",
        terminal_state("controlling", 1),
    );
    runtime.ingest_session(Ok(tab_order_payload(
        checkout_path,
        &tab,
        &tab,
        "w-order:t1",
    )));
    assert_eq!(terminals.attaches(), [("w-order:t1:p".to_owned(), false)]);
}

/// The panes a restart brings back are attached by their holders' starts
/// before the core reads its first session. Those that session lists off
/// screen are released, as any pane that leaves the screen's tabs is.
#[test]
fn a_restored_pane_attached_before_the_first_session_is_released_off_screen() {
    let checkout_path = "/private/tmp/hide-restored-panes";
    let (mut runtime, _) = live_tab_order_runtime(checkout_path);
    let tabs = ["w-order:t1", "w-order:t2"];
    for tab in tabs {
        report_terminal(
            &mut runtime,
            &format!("{tab}:p"),
            terminal_state("controlling", 1),
        );
    }
    runtime.ingest_session(Ok(tab_order_payload(checkout_path, &tabs, &tabs, tabs[0])));
    let states = tabs.map(|tab| {
        runtime
            .terminal_states
            .get(&format!("{tab}:p"))
            .map(|state| state.state.as_str())
    });
    assert_eq!(states, [Some("controlling"), Some("released")]);
}

/// A machine's last pane leaves no layout once its close is drawn, and its
/// node's word that it is closing still reaches the core, which asked for its
/// attach.
#[test]
fn the_last_panes_closing_state_is_kept_once_no_layout_is_left() {
    let mut runtime = runtime();
    runtime.snapshot.status.engine.state = "connected".into();
    assert!(runtime.request_terminal_control("w1:p1"));
    report_terminal(&mut runtime, "w1:p1", terminal_state("controlling", 1));
    assert!(runtime.snapshot.pane_layouts.is_empty());
    assert!(report_terminal(
        &mut runtime,
        "w1:p1",
        terminal_state("closing", 1)
    ));
    assert_eq!(runtime.terminal_states["w1:p1"].state, "closing");
}

/// with-hide/hide-private#464: a project's creation reads the engine's session
/// itself and shows the new pane before the event stream does. A session the
/// stream publishes without that pane yet (its workspace held back while its
/// first layout settles) keeps the pane's terminal and the size its view
/// reported, so its node is not told to forget the pane and keys typed into
/// it do not wait for a view that has already reported. Once the stream has
/// laid the pane out, a later read no longer shows it, or the bound has
/// passed, its absence retires it.
#[test]
fn a_pane_a_read_showed_first_keeps_its_terminal_until_the_stream_lays_it_out() {
    const NEW: &str = "w2:p1";
    let forgot = |terminals: &RecordedTerminals| {
        terminals
            .take()
            .contains(&TerminalControl::Forget { pane: NEW.into() })
    };
    let stream = |mut payload: SessionSnapshotPayload| {
        payload.tab_moves = Some(Default::default());
        payload
    };
    let read = context_payload();
    let mut before = read.clone();
    before.workspaces.retain(|row| row.workspace_id == "w1");
    before.tabs.retain(|row| row.workspace_id == "w1");
    before.panes.retain(|row| row.pane_id != NEW);
    before.layouts.retain(|row| row.workspace_id == "w1");
    before
        .agents
        .retain(|row| row.pane_id.as_deref() != Some(NEW));
    let resize = serde_json::to_vec(&serde_json::json!({
        "schema_version": SCHEMA_VERSION, "kind": "terminal_resize",
        "payload": {"pane_id": NEW, "rows": 40, "cols": 120}
    }))
    .unwrap();

    for ends in ["stream", "bound", "later read"] {
        let mut runtime = runtime();
        let terminals = record_terminals(&mut runtime);
        runtime.ingest_session(Ok(stream(before.clone())));
        // The creation's own read, then its pane's view reports a size.
        runtime.ingest_session(Ok(read.clone()));
        runtime.request_terminal_control(NEW);
        runtime.dispatch_json(&resize);
        terminals.take();
        if ends != "stream" {
            if ends == "bound" {
                for (_, read_at) in &mut runtime.read_ahead.panes {
                    *read_at = 0;
                }
                runtime.ingest_session(Ok(stream(before.clone())));
            } else {
                // A newer read of its own no longer shows the pane: it closed.
                runtime.ingest_session(Ok(before.clone()));
            }
            assert!(forgot(&terminals), "{ends}: the absence retires the pane");
            assert!(!runtime.terminal_sizes.contains_key(NEW), "{ends}");
            continue;
        }
        runtime.ingest_session(Ok(stream(before.clone())));
        assert!(!forgot(&terminals), "the stream is behind the read");
        assert!(runtime.terminal_sizes.contains_key(NEW));
        runtime.ingest_session(Ok(stream(read.clone())));
        assert!(!forgot(&terminals));
        assert!(runtime.terminal_sizes.contains_key(NEW));
        // The stream has shown the pane, so its absence is a close again.
        runtime.ingest_session(Ok(stream(before.clone())));
        assert!(forgot(&terminals), "the stream closed the pane it showed");
        assert!(!runtime.terminal_sizes.contains_key(NEW));
    }
}

/// An answer for which no operation of this runtime is waiting (a late or a
/// foreign one) moves nothing: only an operation Hide started is drawn ahead
/// of the engine.
#[test]
fn pane_mutation_receipts_without_an_operation_move_nothing() {
    let mut runtime = runtime();
    let pane_id = "w1:p1";
    let layout = PaneLayoutSnapshot {
        workspace_id: "w1".to_owned(),
        tab_id: "w1:t1".to_owned(),
        focused_pane_id: pane_id.to_owned(),
        zoomed: false,
        root: PaneLayoutNodeSnapshot::Pane {
            pane_id: pane_id.to_owned(),
        },
    };
    let panes = vec![TerminalPaneSnapshot {
        pane_id: pane_id.to_owned(),
        closed: false,
        ..TerminalPaneSnapshot::default()
    }];
    runtime.snapshot.pane_layouts = vec![layout.clone()];
    runtime.snapshot.focused.surface = Surface::Terminal;
    runtime.snapshot.focused.pane_id = Some(pane_id.to_owned());
    runtime.snapshot.terminal.pane_id = Some(pane_id.to_owned());
    runtime.snapshot.terminal.panes = panes.clone();
    runtime.snapshot.ui_state.selected_pane_id = Some(pane_id.to_owned());

    let receipts = [
        (
            PaneControlAction::Split {
                pane_id: pane_id.to_owned(),
                direction: PaneSplitDirection::Right,
                cwd: Some("/tmp".to_owned()),
            },
            PaneControlOutcome::Acknowledged {
                created_pane_id: Some("w1:p2".to_owned()),
            },
        ),
        (
            PaneControlAction::Focus {
                pane_id: "w1:p2".to_owned(),
            },
            PaneControlOutcome::Acknowledged {
                created_pane_id: None,
            },
        ),
        (
            PaneControlAction::Resize {
                pane_id: pane_id.to_owned(),
                direction: PaneResizeDirection::Right,
                amount: 0.1,
            },
            PaneControlOutcome::Acknowledged {
                created_pane_id: None,
            },
        ),
        (
            PaneControlAction::ToggleZoom {
                pane_id: pane_id.to_owned(),
            },
            PaneControlOutcome::Acknowledged {
                created_pane_id: None,
            },
        ),
        (
            PaneControlAction::Close {
                pane_id: pane_id.to_owned(),
            },
            PaneControlOutcome::Acknowledged {
                created_pane_id: None,
            },
        ),
    ];

    for (action, receipt) in receipts {
        assert!(runtime.ingest_pane_control_result(action, Ok(receipt), 3));
        assert_eq!(runtime.snapshot.pane_layouts, vec![layout.clone()]);
        assert_eq!(runtime.snapshot.terminal.panes, panes);
        assert_eq!(runtime.snapshot.terminal.pane_id.as_deref(), Some(pane_id));
        assert_eq!(runtime.snapshot.focused.pane_id.as_deref(), Some(pane_id));
        assert_eq!(
            runtime.snapshot.ui_state.selected_pane_id.as_deref(),
            Some(pane_id)
        );
    }
}

#[test]
fn attach_failure_names_its_reason_on_that_pane_and_leaves_the_others_idle() {
    let mut runtime = runtime();
    // Both panes are projected the way the runtime projects them, so the
    // untouched one carries a real resting state rather than a zero value
    // a hand-built struct would have handed the assertion for free.
    runtime.ensure_terminal_pane("w1:p1");
    runtime.ensure_terminal_pane("w1:p2");

    let reason = "herdr terminal control failed: no such file or directory";
    let mut failed = terminal_state("unavailable", 7);
    failed.message = Some(format!("{reason}. Retrying in 5 seconds."));
    failed.exit_category = Some("spawn_failed".to_owned());
    failed.retry_decision = "automatic_bounded".to_owned();
    assert!(report_terminal(&mut runtime, "w1:p1", failed));

    let failed = runtime
        .snapshot
        .terminal
        .panes
        .iter()
        .find(|pane| pane.pane_id == "w1:p1")
        .expect("the pane whose attach failed is still projected");
    assert_eq!(failed.transport_state, "unavailable");
    assert!(failed.transport_message.as_ref().unwrap().contains(reason));
    assert_eq!(
        failed.transport_exit_category.as_deref(),
        Some("spawn_failed")
    );
    assert_eq!(failed.transport_retry_decision, "automatic_bounded");

    let untouched = runtime
        .snapshot
        .terminal
        .panes
        .iter()
        .find(|pane| pane.pane_id == "w1:p2")
        .expect("the other pane is still projected");
    assert_eq!(
        untouched.transport_state, "idle",
        "one pane's attach failure must not mark another pane unavailable"
    );
    assert_eq!(untouched.transport_message, None);
    assert_eq!(untouched.transport_exit_category, None);
}

/// The operator's Reconnect asks the pane's node to start again from a
/// first attempt, once, whatever the pane is doing; an observed pane (one
/// another client controls) is asked the same way.
#[test]
fn runtime_owner_conflict_observes_ignores_stale_delivery_and_reconnects_once() {
    let mut runtime = runtime();
    let terminals = record_terminals(&mut runtime);
    runtime.snapshot.navigator.workspaces = vec![workspace(
        "w1",
        "Fixture",
        "/tmp/hide-terminal-session-runtime",
        vec![checkout(
            "w1",
            "checkout-1",
            "/tmp/hide-terminal-session-runtime",
            Some(pane("w1:p1", "/tmp/hide-terminal-session-runtime")),
        )],
    )];
    runtime.ensure_terminal_pane("w1:p1");
    report_terminal(&mut runtime, "w1:p1", terminal_state("observing", 41));
    let reconnect = serde_json::to_vec(&serde_json::json!({
        "schema_version": SCHEMA_VERSION,
        "kind": "reconnect_pane",
        "payload": {"pane_id": "w1:p1"}
    }))
    .expect("reconnect event");
    runtime.dispatch_json(&reconnect);
    assert_eq!(terminals.attaches(), [("w1:p1".to_owned(), true)]);
    assert!(
        !runtime.snapshot.terminal.panes[0].closed,
        "a pane another client controls is not closed"
    );
}

/// B6. A device pane is searched through that device's engine under the id
/// that the engine knows it by; a device that is not connected answers the reason
/// in the find bar instead of searching this machine.
#[test]
fn a_device_pane_is_searched_on_its_own_engine() {
    let fake = FakeEngine::start(|method, params| {
        assert_eq!(method, "read_pane");
        assert_eq!(params["pane"], "w1:p2");
        reply(crate::engine::PaneText {
            text: "alpha\nneedle\nomega\n".to_owned(),
            truncated: false,
        })
    });
    let shared = SharedRuntime::new(runtime());
    let pane = "remote:mini:pane:w1:p2";
    let find = serde_json::to_vec(&serde_json::json!({
        "schema_version": SCHEMA_VERSION,
        "kind": "pane_find",
        "payload": {"pane_id": pane, "term": "needle", "case_sensitive": false,
                    "whole_word": false, "regex": false, "step": 1}
    }))
    .unwrap();
    {
        let mut runtime = shared.lock().unwrap();
        runtime
            .snapshot
            .ui_state
            .device_registrations
            .push(crate::model::DeviceRegistration {
                id: "mini".to_owned(),
                label: "Mini".to_owned(),
                origin: crate::model::LinkOrigin::Dialed {
                    ssh_alias: "mini".to_owned(),
                    naming: crate::model::DeviceNaming::Named,
                },
                host_consent: None,
            });
        runtime.snapshot.status.remote.push(RemoteStatusSnapshot {
            target_id: "mini".to_owned(),
            state: "reconnecting".to_owned(),
            message: None,
            session: None,
            files: RemoteFileListSnapshot::idle(),
            catalog: Default::default(),
            unreachable_since_unix_ms: None,
        });
        runtime.install_remote_control(live::RemoteControlContext::new(
            "mini",
            fake.engine(),
            shared.weak(),
            crate::handle::ChangeNotifier::noop(),
        ));
        runtime.dispatch_json(&find);
        assert_eq!(
            runtime.snapshot.find.unavailable_reason.as_deref(),
            Some("Mini is not connected")
        );
        assert!(fake.calls().is_empty());
        runtime.snapshot.status.remote[0].state = "connected".to_owned();
        runtime.dispatch_json(&find);
    }
    wait(&shared, "the device search", |runtime| {
        runtime.snapshot.find.total == 1
    });
    let runtime = shared.lock().unwrap();
    assert_eq!(runtime.snapshot.find.index, 1);
    assert_eq!(runtime.snapshot.find.pane_id.as_deref(), Some(pane));
    assert!(runtime.snapshot.find.unavailable_reason.is_none());
}

#[test]
fn retiring_a_pane_clears_every_pane_keyed_terminal_state() {
    let mut runtime = runtime();
    let terminals = record_terminals(&mut runtime);
    let pane = "w-retired:p1";
    runtime
        .terminal_states
        .insert(pane.into(), terminal_state("controlling", 7));
    runtime.terminal_sizes.insert(pane.into(), (80, 24));
    runtime.floor_reports.note(pane, Some(floor_report(1000.0)));
    runtime.panes_closing.insert(pane.into());

    assert!(runtime.retain_terminal_pane_state(|known| known != pane));
    assert!(!runtime.terminal_states.contains_key(pane));
    assert!(!runtime.terminal_sizes.contains_key(pane));
    assert!(!runtime.floor_reports.holds(pane));
    assert!(!runtime.panes_closing.contains(pane));
    // Its node forgets it too, so an id the engine reuses starts clean.
    assert_eq!(
        terminals.take(),
        [TerminalControl::Forget { pane: pane.into() }]
    );
}

/// What a window measured with a grid: cells of 8 px, 8 px in from each
/// side, in a canvas `canvas` px wide (`runtime::pane_floor`).
fn floor_report(canvas: f64) -> crate::runtime::pane_floor::FloorReport {
    serde_json::from_value(serde_json::json!({
        "cell_px": 8.0, "canvas_px": canvas, "inset_px": 8.0, "base_cell_px": 8.0,
        "scale": 1.0, "font_size": 14.0, "font_family": "",
    }))
    .unwrap()
}

/// A device pane's split right is judged on the rectangles its device
/// reports, under the id the window reported it by, the core's own name for
/// it, once the window draws the tab, and a window that attaches anew judges
/// by nothing the last one measured.
#[test]
fn a_device_pane_splits_right_on_its_devices_rectangles_by_the_cores_name() {
    let mut runtime = runtime();
    let (tab, wide, narrow) = (
        "remote:mini:tab:w1:t1",
        "remote:mini:pane:w1:p1",
        "remote:mini:pane:w1:p2",
    );
    let frame = |pane_id: &str, x: f64, width: f64| crate::model::RemotePaneLayoutFrame {
        pane_id: pane_id.to_owned(),
        x,
        y: 0.0,
        width,
        height: 1.0,
    };
    runtime.snapshot.status.remote.push(RemoteStatusSnapshot {
        target_id: "mini".to_owned(),
        state: "connected".to_owned(),
        message: None,
        session: Some(RemoteSessionSnapshot {
            workspaces: Vec::new(),
            agents: Vec::new(),
            active_tab_ids: Default::default(),
            focused_workspace_id: None,
            focused_checkout_id: None,
            focused_tab_id: None,
            focused_pane_id: None,
            pane_layouts: vec![crate::model::RemotePaneLayoutSnapshot {
                workspace_id: "remote:mini:workspace:w1".to_owned(),
                tab_id: tab.to_owned(),
                focused_pane_id: wide.to_owned(),
                zoomed: false,
                frames: vec![frame(wide, 0.0, 0.75), frame(narrow, 0.75, 0.25)],
            }],
            pane_hook_tokens: Default::default(),
            issue_tokens: Default::default(),
            issue_links: Default::default(),
        }),
        files: RemoteFileListSnapshot::idle(),
        catalog: Default::default(),
        unreachable_since_unix_ms: None,
    });
    // The device's tab is the one on screen.
    runtime.snapshot.navigator.focused_workspace_id = None;
    runtime.snapshot.navigator.focused_checkout_id = Some("remote:mini:checkout:c1".to_owned());
    runtime
        .visible_tab_ids
        .insert("remote:mini:checkout:c1".to_owned(), tab.to_owned());
    runtime.ui_attached = true;
    assert_eq!(runtime.shown_agent_tabs(), [tab.to_owned()]);
    assert_eq!(
        runtime.split_right_floor(narrow),
        Ok(()),
        "the window has drawn none of the tab"
    );
    // 1280 px: the wide pane splits into halves of 480, the narrow one into 160 less a pixel.
    let (font_size, font_family) = (
        runtime.snapshot.ui_state.terminal_font_size,
        runtime.snapshot.ui_state.terminal_font_family.clone(),
    );
    runtime.dispatch_json(
        &serde_json::to_vec(&serde_json::json!({
            "schema_version": SCHEMA_VERSION, "kind": "terminal_resize",
            "payload": {"pane_id": narrow, "rows": 24, "cols": 30, "floor": {
                "cell_px": 8.0, "canvas_px": 1276.0, "inset_px": 8.0, "base_cell_px": 8.0,
                "scale": 1.0, "font_size": font_size, "font_family": font_family,
            }},
        }))
        .unwrap(),
    );
    assert_eq!(runtime.split_right_floor(wide), Ok(()));
    assert_eq!(
        runtime.split_right_floor(narrow),
        Err(crate::model::PaneFloorRefusal::TooNarrow)
    );
    // The terminal menu reads the same answer, published with the report.
    assert_eq!(
        runtime.snapshot.pane_floor.split_right.get(narrow),
        Some(&crate::model::PaneFloorRefusal::TooNarrow)
    );
    // A window attached anew has drawn nothing yet: the last one's measure,
    // which refused `narrow`, judges nothing.
    let attach = |runtime: &mut Runtime, attached: bool| {
        runtime.dispatch_json(
            &serde_json::to_vec(&serde_json::json!({
                "schema_version": SCHEMA_VERSION, "kind": "ui_attached",
                "payload": {"attached": attached},
            }))
            .unwrap(),
        );
    };
    attach(&mut runtime, false);
    attach(&mut runtime, true);
    assert_eq!(runtime.split_right_floor(narrow), Ok(()));
}

/// B1: the keyboard can leave a pane without a key (the engine's own focus move,
/// a close focusing a neighbour, the editor taking it). The nodes hear where
/// it went, so the operator's next key into the old pane moves it back.
#[test]
fn the_nodes_hear_where_the_keyboard_went_without_a_key() {
    let checkout_path = "/private/tmp/hide-nodes-hear-keyboard";
    let (mut runtime, _) = live_tab_order_runtime(checkout_path);
    runtime.ingest_session(Ok(super::session_navigation::split_tab_payload(
        checkout_path,
        "w-order:b",
    )));
    let terminals = record_terminals(&mut runtime);
    let typed = |pane: &str| TerminalReport::Input {
        pane: pane.into(),
        at_unix_ms: 1,
        submitted: false,
        focus: true,
    };
    let focus_told = |terminals: &RecordedTerminals| {
        terminals
            .take()
            .into_iter()
            .filter_map(|control| match control {
                TerminalControl::Focus { pane } => Some(pane),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(runtime.ingest_terminal_reports(vec![typed("w-order:a")]));
    runtime.snapshot_delta_payload(0);
    assert_eq!(focus_told(&terminals), [Some("w-order:a".to_owned())]);
    // The engine moved the keyboard on its own; the screen kept typing in p1.
    runtime.snapshot.terminal.pane_id = Some("w-order:b".into());
    runtime.snapshot_delta_payload(0);
    assert_eq!(focus_told(&terminals), [Some("w-order:b".to_owned())]);
    assert!(runtime.ingest_terminal_reports(vec![typed("w-order:a")]));
    assert_eq!(
        runtime.snapshot.terminal.pane_id.as_deref(),
        Some("w-order:a")
    );
    // The editor took the keyboard: no pane has it, and a key into the
    // terminal it left brings it back.
    runtime.snapshot_delta_payload(0);
    terminals.take();
    runtime.snapshot.focused.surface = Surface::RightPanel;
    runtime.snapshot_delta_payload(0);
    assert_eq!(focus_told(&terminals), [None]);
    assert!(runtime.ingest_terminal_reports(vec![typed("w-order:a")]));
    assert_eq!(runtime.snapshot.focused.surface, Surface::Terminal);
    // Nothing moved: nothing is told again.
    runtime.snapshot_delta_payload(0);
    terminals.take();
    runtime.snapshot_delta_payload(0);
    assert!(focus_told(&terminals).is_empty());
}

/// A pane retired between the core's attach and its node's first report is
/// still forgotten at its node: otherwise the node keeps its session, counts
/// it against its cap and feeds its output to the screens.
#[test]
fn a_pane_retired_before_its_first_report_is_forgotten_at_its_node() {
    let mut runtime = runtime();
    let terminals = record_terminals(&mut runtime);
    let pane = "w-early:p1";
    assert!(runtime.request_terminal_control(pane));
    assert!(matches!(
        terminals.take().as_slice(),
        [TerminalControl::Attach { pane: attached, .. }] if attached == pane
    ));
    runtime.retain_terminal_pane_state(|known| known != pane);
    assert_eq!(
        terminals.take(),
        [TerminalControl::Forget { pane: pane.into() }]
    );
    // Forgotten once: a later pass asks nothing more.
    runtime.retain_terminal_pane_state(|known| known != pane);
    assert!(terminals.take().is_empty());
}

/// AC8, R7, SC5. Attaching every tab the operator ever visited left a
/// child process and a server-side render alive for each one. Only the tab
/// on screen and the four before it keep their panes attached; the rest
/// are released, say so, and attach again on the next visit.
#[test]
fn only_the_last_five_shown_tabs_keep_their_panes_attached() {
    /// Reports every attach the core asked for as its node would, and
    /// returns the panes it released.
    fn answer(runtime: &mut Runtime, terminals: &RecordedTerminals) -> (Vec<String>, Vec<String>) {
        let (mut attached, mut released) = (Vec::new(), Vec::new());
        for control in terminals.take() {
            match control {
                TerminalControl::Attach { pane, .. } => {
                    report_terminal(runtime, &pane, terminal_state("controlling", 1));
                    attached.push(pane);
                }
                TerminalControl::Release { pane, .. } => released.push(pane),
                _ => {}
            }
        }
        (attached, released)
    }
    let checkout_path = "/private/tmp/hide-attach-window";
    let (mut runtime, checkout_id) = live_tab_order_runtime(checkout_path);
    let terminals = record_terminals(&mut runtime);
    let tabs = [
        "w-order:t1",
        "w-order:t2",
        "w-order:t3",
        "w-order:t4",
        "w-order:t5",
        "w-order:t6",
        "w-order:t7",
    ];
    runtime.ingest_session(Ok(tab_order_payload(
        checkout_path,
        &tabs,
        &tabs,
        "w-order:t1",
    )));
    let (attached, _) = answer(&mut runtime, &terminals);
    assert_eq!(attached, ["w-order:t1:p"]);
    let mut released = Vec::new();
    for tab_id in &tabs[1..] {
        assert!(runtime.dispatch_json(&focus_tab_event(&checkout_id, tab_id)));
        released.extend(answer(&mut runtime, &terminals).1);
    }
    released.sort();
    assert_eq!(released, ["w-order:t1:p", "w-order:t2:p"]);
    let attached = runtime
        .terminal_states
        .iter()
        .filter(|(_, state)| state.state == "controlling")
        .map(|(pane, _)| pane.clone())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        attached,
        [
            "w-order:t3:p",
            "w-order:t4:p",
            "w-order:t5:p",
            "w-order:t6:p",
            "w-order:t7:p"
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>(),
        "the attach window is not the last five tabs shown"
    );

    // A released pane says what happened to it rather than looking broken.
    let released = runtime
        .snapshot()
        .terminal
        .panes
        .iter()
        .find(|pane| pane.pane_id == "w-order:t1:p")
        .expect("a released pane keeps its projection entry")
        .clone();
    assert_eq!(released.transport_state, "released");
    assert!(released.transport_exit_category.is_none());
    assert_eq!(
        runtime
            .snapshot()
            .status
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.kind == "terminal.session_released"
                && diagnostic.message.contains("w-order:t1:p"))
            .count(),
        1
    );

    // An update that changes nothing must not attach any of them again.
    runtime.ingest_session(Ok(tab_order_payload(
        checkout_path,
        &tabs,
        &tabs,
        "w-order:t7",
    )));
    assert!(
        terminals.attaches().is_empty(),
        "an idle update re-attached a released pane"
    );

    // Going back attaches that tab's pane once and releases the oldest.
    assert!(runtime.dispatch_json(&focus_tab_event(&checkout_id, "w-order:t1")));
    let (attached, released) = answer(&mut runtime, &terminals);
    assert_eq!(attached, ["w-order:t1:p"]);
    assert_eq!(released, ["w-order:t3:p"]);
}

/// Five tabs hold nine panes, so retaining five pane IDs cannot accidentally
/// satisfy the five-tab policy. The sixth is a newly acknowledged single pane.
const RETENTION_PATH: &str = "/private/tmp/hide-retention-creation";
const RETENTION_TABS: [&str; 6] = [
    "w-order:t1",
    "w-order:t2",
    "w-order:t3",
    "w-order:t4",
    "w-order:t5",
    "w-order:t6",
];

fn retention_session(path: &str, tabs: &[&str], selected: &str) -> SessionSnapshotPayload {
    let mut value = tab_order_payload(path, tabs, tabs, selected);
    for (index, tab) in tabs
        .iter()
        .enumerate()
        .filter(|(index, _)| (1..5).contains(index))
    {
        let other = format!("{tab}:other");
        value
            .panes
            .push(serde_json::from_value(serde_json::json!({"pane_id":other,"cwd":path})).unwrap());
        let layout = &mut value.layouts[index];
        layout.panes[0].rect.width = 40;
        layout.panes.push(
            serde_json::from_value(serde_json::json!({
                "pane_id":other,"rect":{"x":40,"y":0,"width":40,"height":24}
            }))
            .unwrap(),
        );
        layout.splits = serde_json::from_value(serde_json::json!([{
            "id":"split_0_root","direction":"right","ratio":0.5,
            "rect":{"x":0,"y":0,"width":80,"height":24}
        }]))
        .unwrap();
    }
    value
}

fn answer_retention_attaches(runtime: &mut Runtime, terminals: &RecordedTerminals) {
    for control in terminals.take() {
        if let TerminalControl::Attach { pane, .. } = control {
            report_terminal(runtime, &pane, terminal_state("controlling", 1));
        }
    }
}

fn retained_pane_ids(runtime: &Runtime) -> BTreeSet<String> {
    runtime
        .snapshot()
        .terminal
        .panes
        .iter()
        .filter(|pane| pane.transport_state != "released")
        .map(|pane| pane.pane_id.clone())
        .collect()
}

fn focus_retention_tab(
    runtime: &mut Runtime,
    terminals: &RecordedTerminals,
    checkout: &str,
    tab: &str,
) {
    runtime.dispatch_json(&focus_tab_event(checkout, tab));
    runtime.complete_lane_tab(
        RemoteControlAction::FocusTab { tab_id: tab.into() },
        Ok(RemoteControlOutcome::Acknowledged {
            created_tab_id: None,
            created_pane_id: None,
        }),
        0,
    );
    answer_retention_attaches(runtime, terminals);
}

fn retention_runtime(existing_sixth: bool) -> (Runtime, String, Arc<RecordedTerminals>) {
    let (mut runtime, checkout) = live_tab_order_runtime(RETENTION_PATH);
    let terminals = record_terminals(&mut runtime);
    let tabs = &RETENTION_TABS[..if existing_sixth { 6 } else { 5 }];
    runtime.ingest_session(Ok(retention_session(RETENTION_PATH, tabs, tabs[0])));
    answer_retention_attaches(&mut runtime, &terminals);
    for tab in &tabs[1..5] {
        focus_retention_tab(&mut runtime, &terminals, &checkout, tab);
    }
    (runtime, checkout, terminals)
}

fn acknowledge_retention_tab(runtime: &mut Runtime, open_owner: bool) {
    let path = RETENTION_PATH;
    let action = if open_owner {
        RemoteControlAction::OpenOwner {
            owner: crate::checkout_owner::OwnerOpen::Worktree {
                path: path.into(),
                repository_root: path.into(),
                label: "order".into(),
            },
            cwd: path.into(),
            label: "6".into(),
            area_id: None,
            group_id: None,
            admission_id: None,
        }
    } else {
        RemoteControlAction::CreateTab {
            workspace_id: "w-order".into(),
            cwd: path.into(),
            label: "6".into(),
            area_id: None,
            group_id: None,
            admission_id: None,
        }
    };
    runtime.complete_lane_tab(
        action,
        Ok(RemoteControlOutcome::Acknowledged {
            created_tab_id: Some(RETENTION_TABS[5].into()),
            created_pane_id: Some("w-order:t6:p".into()),
        }),
        0,
    );
}

fn expected_retention_ids(tabs: &[&str]) -> BTreeSet<String> {
    tabs.iter()
        .flat_map(|tab| {
            let mut panes = vec![format!("{tab}:p")];
            if RETENTION_TABS[1..5].contains(tab) {
                panes.push(format!("{tab}:other"));
            }
            panes
        })
        .collect()
}

#[test]
fn sixth_tab_ack_before_projection_keeps_every_retained_pane() {
    let (mut runtime, _checkout, terminals) = retention_runtime(false);
    let path = RETENTION_PATH;
    let tabs = RETENTION_TABS;
    let before = retained_pane_ids(&runtime);
    assert_eq!(before.len(), 9);
    acknowledge_retention_tab(&mut runtime, true);
    runtime.ingest_session(Ok(retention_session(path, &tabs[..5], tabs[4])));
    assert_eq!(
        retained_pane_ids(&runtime),
        before
            .into_iter()
            .filter(|pane| pane != "w-order:t1:p")
            .collect(),
        "the four retained tabs keep all eight panes while the new pane awaits projection"
    );
    assert!(
        runtime
            .snapshot()
            .status
            .last_error
            .as_ref()
            .is_none_or(|error| error.kind != "pane.projection_unavailable")
    );

    runtime.ingest_session(Ok(retention_session(path, &tabs, tabs[5])));
    answer_retention_attaches(&mut runtime, &terminals);
    let expected = [
        "w-order:t2:p",
        "w-order:t2:other",
        "w-order:t3:p",
        "w-order:t3:other",
        "w-order:t4:p",
        "w-order:t4:other",
        "w-order:t5:p",
        "w-order:t5:other",
        "w-order:t6:p",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<BTreeSet<_>>();
    assert_eq!(retained_pane_ids(&runtime), expected);
    assert_eq!(
        runtime
            .snapshot()
            .terminal
            .panes
            .iter()
            .find(|pane| pane.pane_id == "w-order:t1:p")
            .unwrap()
            .transport_state,
        "released"
    );

    // A confirmed close is still authoritative while the other tabs remain.
    runtime.ingest_session(Ok(retention_session(path, &tabs[..5], tabs[4])));
    assert!(
        !runtime
            .snapshot()
            .terminal
            .panes
            .iter()
            .any(|pane| pane.pane_id == "w-order:t6:p")
    );
    assert!(
        expected
            .iter()
            .filter(|pane| pane.as_str() != "w-order:t6:p")
            .all(|pane| retained_pane_ids(&runtime).contains(pane))
    );
}

#[test]
fn sixth_tab_creation_orders_and_existing_tab_keep_exact_membership_on_revisits() {
    // Opening an owner and creating in a known workspace share retention.
    // Ordered projection may land on either side of the control reply.
    for (open_owner, projection_first, existing) in [
        (true, false, false),
        (true, true, false),
        (false, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let (mut runtime, checkout, terminals) = retention_runtime(existing);
        let tabs = RETENTION_TABS;
        let after = || retention_session(RETENTION_PATH, &tabs, tabs[5]);
        if existing {
            focus_retention_tab(&mut runtime, &terminals, &checkout, tabs[5]);
        } else {
            if projection_first {
                runtime.ingest_session(Ok(after()));
            }
            acknowledge_retention_tab(&mut runtime, open_owner);
            // A known workspace can already draw its created pane from the
            // reply. No pending read may discard another tab's metadata.
            if !projection_first {
                runtime.ingest_session(Ok(retention_session(RETENTION_PATH, &tabs[..5], tabs[4])));
                let pending_tabs = if open_owner { &tabs[1..5] } else { &tabs[1..] };
                assert_eq!(
                    retained_pane_ids(&runtime),
                    expected_retention_ids(pending_tabs)
                );
            }
        }
        runtime.ingest_session(Ok(after()));
        answer_retention_attaches(&mut runtime, &terminals);
        assert_eq!(
            retained_pane_ids(&runtime),
            expected_retention_ids(&tabs[1..])
        );
        assert!(runtime.provisional_tabs.is_empty());
        let mut recent = tabs[1..].to_vec();
        for _ in 0..2 {
            for tab in tabs {
                focus_retention_tab(&mut runtime, &terminals, &checkout, tab);
                recent.retain(|known| *known != tab);
                recent.push(tab);
                if recent.len() > 5 {
                    recent.remove(0);
                }
                assert_eq!(retained_pane_ids(&runtime), expected_retention_ids(&recent));
            }
        }
    }
}

#[test]
fn unconfirmed_owner_creation_expires_without_erasing_live_panes() {
    let (mut runtime, _checkout, terminals) = retention_runtime(false);
    let tabs = RETENTION_TABS;
    acknowledge_retention_tab(&mut runtime, true);
    runtime.ingest_session(Ok(retention_session(RETENTION_PATH, &tabs[..5], tabs[4])));
    let pending = retained_pane_ids(&runtime);
    assert_eq!(pending, expected_retention_ids(&tabs[1..5]));
    runtime.tick_async_operations(unix_milliseconds() + CLOSE_STAGE_TIMEOUT_MS + 1);
    assert!(runtime.take_republish_request());
    runtime.ingest_session(Ok(retention_session(RETENTION_PATH, &tabs[..5], tabs[4])));
    answer_retention_attaches(&mut runtime, &terminals);
    assert_eq!(retained_pane_ids(&runtime), pending);
    assert!(runtime.provisional_tabs.is_empty());
    assert_eq!(
        runtime
            .snapshot()
            .status
            .last_error
            .as_ref()
            .map(|error| error.kind.as_str()),
        Some("pane.projection_unavailable")
    );
    assert!(
        !runtime
            .snapshot()
            .terminal
            .panes
            .iter()
            .any(|pane| pane.pane_id == "w-order:t6:p")
    );
}

#[test]
fn connection_loss_cancels_acknowledged_creation_before_reconnect() {
    // Include the known-workspace drawing: it must not resurrect a tab on
    // the next server after the connection that acknowledged it was lost.
    for open_owner in [false, true] {
        let (mut runtime, _checkout, _terminals) = retention_runtime(false);
        acknowledge_retention_tab(&mut runtime, open_owner);
        runtime.ingest_session(Err(SessionFetchError::Unreachable(
            "private server ended".into(),
        )));
        assert_eq!(runtime.snapshot().status.engine.state, "unreachable");
        assert!(runtime.provisional_tabs.is_empty());
        let tabs = RETENTION_TABS;
        runtime.ingest_session(Ok(retention_session(RETENTION_PATH, &tabs[..5], tabs[4])));
        assert!(
            !runtime
                .snapshot()
                .pane_layouts
                .iter()
                .any(|layout| layout.tab_id == tabs[5])
        );
        assert!(
            !runtime
                .snapshot()
                .terminal
                .panes
                .iter()
                .any(|pane| pane.pane_id == "w-order:t6:p")
        );
    }
}

/// Checkout A holds five one-pane tabs and checkout B one, in one session.
/// Each root is a repository of its own, so the catalog keeps them apart.
fn two_checkout_session(root_a: &str, root_b: &str, focused_tab: &str) -> SessionSnapshotPayload {
    let tabs = (1..=5)
        .map(|number| ("wa", format!("wa:t{number}"), root_a))
        .chain([("wb", "wb:t1".to_owned(), root_b)])
        .collect::<Vec<_>>();
    let focused_workspace = &focused_tab[..2];
    crate::sidebar::owned_label_fixture(serde_json::json!({
        "agents": [],
        "focused_workspace_id": focused_workspace,
        "focused_pane_id": format!("{focused_tab}:p"),
        "workspaces": [
            {"workspace_id": "wa", "label": "a", "active_tab_id": if focused_workspace == "wa" { focused_tab } else { "wa:t5" }},
            {"workspace_id": "wb", "label": "b", "active_tab_id": "wb:t1"}
        ],
        "tabs": tabs.iter().map(|(workspace, tab, _)| serde_json::json!({
            "workspace_id": workspace, "tab_id": tab, "label": ""
        })).collect::<Vec<_>>(),
        "panes": tabs.iter().map(|(_, tab, root)| serde_json::json!({
            "pane_id": format!("{tab}:p"), "cwd": root
        })).collect::<Vec<_>>(),
        "layouts": tabs.iter().map(|(workspace, tab, _)| serde_json::json!({
            "workspace_id": workspace,
            "tab_id": tab,
            "zoomed": false,
            "area": {"x": 0, "y": 0, "width": 80, "height": 24},
            "focused_pane_id": format!("{tab}:p"),
            "panes": [{"pane_id": format!("{tab}:p"), "rect": {"x": 0, "y": 0, "width": 80, "height": 24}}],
            "splits": []
        })).collect::<Vec<_>>()
    }))
    .expect("two-checkout session payload")
}

/// ARCHITECTURE.md, Panes, tabs and the attach window: terminal metadata
/// belongs to each session pane, whichever pane is selected. A checkout
/// switch selects another pane; the panes of the checkout left behind keep
/// their entries while their tabs are among the last five shown, the one
/// that fell out keeps its `released` entry, and nothing moves on return.
#[test]
fn a_checkout_switch_keeps_the_other_checkouts_retained_and_released_entries() {
    let mut runtime = live_runtime();
    let terminals = record_terminals(&mut runtime);
    let roots = scratch_dir("hide-checkout-retention-");
    let [root_a, root_b] = ["a", "b"].map(|name| {
        let root = roots.path().join(name);
        std::fs::create_dir_all(&root).expect("checkout folder");
        assert!(
            std::process::Command::new("git")
                .args(["init", "-q", "-b", "main"])
                .current_dir(&root)
                .status()
                .expect("git init runs")
                .success()
        );
        root.to_string_lossy().into_owned()
    });
    runtime.snapshot.ui_state.workspace_registrations = [("a", &root_a), ("b", &root_b)]
        .map(|(name, path)| WorkspaceRegistration {
            primary_checkout_id: None,
            id: format!("workspace:{name}"),
            label: name.to_owned(),
            path: path.clone(),
            device_id: crate::node::TEST_NODE.to_owned(),
            pinned: false,
            temporary: None,
        })
        .to_vec();
    runtime.rebuild_catalog();
    let checkout_of = |runtime: &Runtime, workspace_id: &str| {
        runtime
            .snapshot
            .navigator
            .workspaces
            .iter()
            .find(|workspace| workspace.id == workspace_id)
            .and_then(|workspace| workspace.checkouts.first())
            .map(|checkout| checkout.id.clone())
            .expect("registered checkout")
    };
    let checkout_a = checkout_of(&runtime, "workspace:a");
    let checkout_b = checkout_of(&runtime, "workspace:b");
    let focus_checkout = |workspace_id: &str, checkout_id: &str| {
        serde_json::to_vec(&serde_json::json!({
            "schema_version": SCHEMA_VERSION,
            "kind": "focus_checkout",
            "payload": {"workspace_id": workspace_id, "checkout_id": checkout_id}
        }))
        .expect("focus checkout event")
    };
    runtime.dispatch_json(&focus_checkout("workspace:a", &checkout_a));
    runtime.ingest_session(Ok(two_checkout_session(&root_a, &root_b, "wa:t1")));
    answer_retention_attaches(&mut runtime, &terminals);
    for number in 2..=5 {
        let tab = format!("wa:t{number}");
        runtime.dispatch_json(
            &serde_json::to_vec(&serde_json::json!({
                "schema_version": SCHEMA_VERSION,
                "kind": "focus_tab",
                "payload": {"workspace_id": "workspace:a", "checkout_id": checkout_a, "tab_id": tab}
            }))
            .expect("focus tab event"),
        );
        runtime.complete_lane_tab(
            RemoteControlAction::FocusTab { tab_id: tab },
            Ok(RemoteControlOutcome::Acknowledged {
                created_tab_id: None,
                created_pane_id: None,
            }),
            0,
        );
        answer_retention_attaches(&mut runtime, &terminals);
    }
    let panes =
        |tabs: &[&str]| -> BTreeSet<String> { tabs.iter().map(|tab| format!("{tab}:p")).collect() };
    let released_entry = |runtime: &Runtime| {
        runtime
            .snapshot()
            .terminal
            .panes
            .iter()
            .find(|pane| pane.pane_id == "wa:t1:p")
            .map(|pane| pane.transport_state.clone())
    };
    assert_eq!(
        retained_pane_ids(&runtime),
        panes(&["wa:t1", "wa:t2", "wa:t3", "wa:t4", "wa:t5"])
    );

    // B's tab is the sixth shown: A's first tab leaves the window, and A's
    // other four stay attached with their entries while B is in front.
    let last_five = panes(&["wa:t2", "wa:t3", "wa:t4", "wa:t5", "wb:t1"]);
    assert!(runtime.dispatch_json(&focus_checkout("workspace:b", &checkout_b)));
    answer_retention_attaches(&mut runtime, &terminals);
    assert_eq!(
        runtime.snapshot().terminal.pane_id.as_deref(),
        Some("wb:t1:p")
    );
    assert_eq!(retained_pane_ids(&runtime), last_five);
    assert_eq!(released_entry(&runtime).as_deref(), Some("released"));
    runtime.ingest_session(Ok(two_checkout_session(&root_a, &root_b, "wb:t1")));
    answer_retention_attaches(&mut runtime, &terminals);
    assert_eq!(retained_pane_ids(&runtime), last_five);
    assert_eq!(released_entry(&runtime).as_deref(), Some("released"));

    // A comes forward on its remembered tab, already in the window.
    assert!(runtime.dispatch_json(&focus_checkout("workspace:a", &checkout_a)));
    answer_retention_attaches(&mut runtime, &terminals);
    assert_eq!(
        runtime.snapshot().terminal.pane_id.as_deref(),
        Some("wa:t5:p")
    );
    assert_eq!(retained_pane_ids(&runtime), last_five);
    assert_eq!(released_entry(&runtime).as_deref(), Some("released"));
    assert!(
        terminals.attaches().is_empty(),
        "nothing in the window attaches again"
    );
}

/// AC15, R11, SC7. The engine closes the PTY before it reports the pane gone,
/// so the attach child ends while the pane is still drawn. Reading that as
/// a transport failure is what flashed "terminal attach ended" over a pane
/// the operator had just closed. The core tells the pane's node the close
/// is Hide's own, and the node reports the end as closing.
#[test]
fn close_projection_a_close_hide_asked_for_is_not_a_transport_failure() {
    let checkout_path = "/private/tmp/hide-close-projection";
    let (mut runtime, _checkout_id) = live_tab_order_runtime(checkout_path);
    let terminals = record_terminals(&mut runtime);
    let tabs = ["w-order:t1"];
    runtime.ingest_session(Ok(tab_order_payload(
        checkout_path,
        &tabs,
        &tabs,
        "w-order:t1",
    )));
    let pane_id = "w-order:t1:p";
    report_terminal(&mut runtime, pane_id, terminal_state("controlling", 1));
    terminals.take();

    let close = serde_json::to_vec(&serde_json::json!({
        "schema_version": SCHEMA_VERSION,
        "kind": "close_pane",
        "payload": {"pane_id": pane_id, "confirmed": true}
    }))
    .expect("close pane event");
    runtime.dispatch_json(&close);
    assert!(
        terminals.take().contains(&TerminalControl::Closing {
            pane: pane_id.into(),
            closing: true
        }),
        "the pane's node was not told the close is Hide's"
    );
    assert!(report_terminal(
        &mut runtime,
        pane_id,
        terminal_state("closing", 1)
    ));

    let pane = runtime
        .snapshot()
        .terminal
        .panes
        .iter()
        .find(|pane| pane.pane_id == pane_id)
        .expect("the pane is still drawn until Herdr removes it")
        .clone();
    assert_eq!(pane.transport_state, "closing");
    assert!(pane.transport_message.is_none());
}

/// The other half of the same rule: a close that is not the pane going
/// away still reports itself exactly as it did.
#[test]
fn close_projection_a_failure_on_a_living_pane_still_reports_ended() {
    let checkout_path = "/private/tmp/hide-close-failure";
    let (mut runtime, _checkout_id) = live_tab_order_runtime(checkout_path);
    let terminals = record_terminals(&mut runtime);
    let tabs = ["w-order:t1"];
    runtime.ingest_session(Ok(tab_order_payload(
        checkout_path,
        &tabs,
        &tabs,
        "w-order:t1",
    )));
    let pane_id = "w-order:t1:p";
    report_terminal(&mut runtime, pane_id, terminal_state("controlling", 1));
    let mut ended = terminal_state("ended", 1);
    ended.message = Some("herdr terminal session control exited with status 1".to_owned());
    ended.exit_category = Some("terminal_closed".to_owned());
    assert!(report_terminal(&mut runtime, pane_id, ended));
    assert!(
        !terminals
            .take()
            .iter()
            .any(|control| matches!(control, TerminalControl::Closing { closing: true, .. })),
        "a pane Hide did not close was told it is closing"
    );

    let pane = runtime
        .snapshot()
        .terminal
        .panes
        .iter()
        .find(|pane| pane.pane_id == pane_id)
        .expect("the pane is still projected")
        .clone();
    assert_eq!(pane.transport_state, "ended");
    assert!(pane.transport_message.is_some());
}

/// ⌘F on an agent with its own find hands the pane to that search where
/// the engine holds none of the pane's history (a full-screen agent), and opens
/// Hide's find bar where it holds some (an agent drawing inline); each answer
/// names the request that asked. Claude Code's transcript toggles on the key
/// that opens it, so a second ⌘F inside it only starts a new search.
#[test]
fn find_opens_the_agents_own_search_only_where_the_engine_holds_no_history() {
    let history = Arc::new(Mutex::new(0_u64));
    let screen = Arc::new(Mutex::new(String::from("❯ \n  ? for shortcuts\n")));
    let fake = {
        let history = Arc::clone(&history);
        let screen = Arc::clone(&screen);
        FakeEngine::start(move |method, params| match method {
            "pane_scroll" => reply(Some(crate::find::pane::PaneScroll {
                offset_from_bottom: 0,
                max_offset_from_bottom: *history.lock().unwrap(),
            })),
            "read_pane" => {
                assert_eq!(params["source"], "visible");
                reply(crate::engine::PaneText {
                    text: screen.lock().unwrap().clone(),
                    truncated: false,
                })
            }
            "send_keys" => reply(()),
            other => panic!("unexpected {other}"),
        })
    };
    let pane = "w1:p1";
    let shared = SharedRuntime::new(runtime());
    {
        let mut runtime = shared.lock().unwrap();
        runtime.live = Some(live::LiveContext {
            runtime: shared.weak(),
            ..fake.live()
        });
        runtime
            .terminal_states
            .insert(pane.to_owned(), terminal_state("controlling", 1));
        runtime.ensure_terminal_pane(pane);
    }
    shared.lock().unwrap().snapshot.navigator.agents = crate::sidebar::project_agents(
        serde_json::from_value(serde_json::json!({
            "agents": [{"pane_id": pane, "agent": "claude", "state_change_seq": 1}]
        }))
        .unwrap(),
    )
    .agents;
    assert!(shared.lock().unwrap().snapshot.navigator.agents[0].own_find);
    let open = |request_id: &str| {
        shared.lock().unwrap().dispatch_json(
            &serde_json::to_vec(&serde_json::json!({
                "schema_version": SCHEMA_VERSION, "kind": "pane_find_open",
                "payload": {"pane_id": pane, "request_id": request_id}
            }))
            .unwrap(),
        );
        let answered = |runtime: &Runtime| {
            runtime
                .snapshot
                .find
                .opened
                .clone()
                .filter(|opened| opened.request_id == request_id)
        };
        wait(&shared, request_id, |runtime| answered(runtime).is_some());
        answered(&shared.lock().unwrap()).unwrap().route
    };
    let sent_keys = || {
        fake.calls()
            .into_iter()
            .filter(|(method, _)| *method == "send_keys")
            .map(|(_, params)| params["keys"].clone())
            .collect::<Vec<_>>()
    };

    assert_eq!(open("from-the-prompt"), PaneFindRoute::Agent);
    assert_eq!(sent_keys(), vec![serde_json::json!(["ctrl+o", "/"])]);

    *screen.lock().unwrap() =
        "⏺ earlier turn\n  Showing detailed transcript · ctrl+o to toggle · n/N to navigate\n"
            .into();
    assert_eq!(open("inside-the-transcript"), PaneFindRoute::Agent);
    assert_eq!(sent_keys()[1], serde_json::json!(["/"]));

    *history.lock().unwrap() = 120;
    assert_eq!(open("inline"), PaneFindRoute::Bar);
    assert_eq!(sent_keys().len(), 2, "an inline agent hears nothing");
    assert_eq!(
        shared.lock().unwrap().snapshot.find.unavailable_reason,
        None
    );
}

/// Terminal bytes never reach the core, so no frame rebuilds every pane's
/// operator state under the runtime lock, and a node repeating a pane's
/// state derives nothing; an actual transport transition derives the headers
/// once.
#[test]
fn transport_transitions_derive_pane_headers_once_each() {
    let mut runtime = runtime();
    let id = "w-frame:p1";
    runtime.snapshot.terminal.panes = vec![TerminalPaneSnapshot {
        pane_id: id.into(),
        transport_state: "controlling".into(),
        ..Default::default()
    }];
    report_terminal(&mut runtime, id, terminal_state("controlling", 1));
    let before = runtime.pane_header_derivations;
    for _ in 0..100 {
        report_terminal(&mut runtime, id, terminal_state("controlling", 1));
    }
    assert_eq!(runtime.pane_header_derivations, before);
    report_terminal(&mut runtime, id, terminal_state("unavailable", 1));
    assert_eq!(
        runtime.snapshot.terminal.panes[0].transport_state,
        "unavailable"
    );
    assert_eq!(runtime.pane_header_derivations, before + 1);
}

/// A pane whose restore failed is never attached blindly: after tab rotation
/// releases it out of the attach window, revisiting it sends no Attach; the
/// same holds for a failed pane on a connected device.
#[test]
fn failed_restored_pane_is_never_attached_after_tab_rotation_local_or_remote() {
    let mut runtime = runtime();
    let terminals = record_terminals(&mut runtime);

    let mut failed_pane = pane("w1:p1", "/tmp/hide-failed-restore");
    failed_pane.failed_terminal_id = Some("terminal-w1-p1".into());
    let mut ck = checkout("w1", "ck1", "/tmp/hide-failed-restore", Some(failed_pane));
    ck.tabs[0].id = Some("w1:t1".into());
    for i in 2..=7 {
        let mut extra = tab(
            "w1",
            "ck1",
            Some(pane(&format!("w1:p{i}"), "/tmp/hide-failed-restore")),
        );
        extra.id = Some(format!("w1:t{i}"));
        extra.label = Some(format!("tab-{i}"));
        ck.tabs.push(extra);
    }
    runtime.snapshot.navigator.workspaces = vec![workspace(
        "w1",
        "Fixture",
        "/tmp/hide-failed-restore",
        vec![ck],
    )];
    for i in 1..=7 {
        runtime
            .snapshot
            .pane_layouts
            .push(crate::model::PaneLayoutSnapshot {
                workspace_id: "w1".into(),
                tab_id: format!("w1:t{i}"),
                focused_pane_id: format!("w1:p{i}"),
                zoomed: false,
                root: crate::model::PaneLayoutNodeSnapshot::Pane {
                    pane_id: format!("w1:p{i}"),
                },
            });
    }

    // Direct request_terminal_control on the failed pane sends no Attach.
    assert!(!runtime.request_terminal_control("w1:p1"));
    assert!(terminals.attaches().is_empty());

    // Simulate the failed pane being marked released after rotating through 6
    // other tabs outside ATTACHED_TAB_LIMIT = 5.
    runtime
        .terminal_states
        .insert("w1:p1".into(), terminal_state("released", 1));
    runtime.snapshot.tab.id = Some("w1:t2".into());
    runtime.track_visible_tab_attachments();
    let _ = terminals.take();

    // Revisit the failed pane's tab: neither sync_terminal_intents nor
    // request_terminal_control may send Attach.
    runtime.snapshot.tab.id = Some("w1:t1".into());
    runtime.track_visible_tab_attachments();
    assert!(!runtime.request_terminal_control("w1:p1"));
    assert!(
        terminals.attaches().is_empty(),
        "revisiting a failed pane must send no Attach"
    );

    // Connected device's failed pane is also never attached during
    // reconcile_remote_terminal_panes, while a healthy peer attaches normally.
    let remote_failed = "remote:mini:pane:w9:p1";
    let remote_ok = "remote:mini:pane:w9:p2";
    let mut rf_pane = pane(remote_failed, "/tmp/hide-remote");
    rf_pane.failed_terminal_id = Some("terminal-remote-p1".into());
    let mut remote_ck = checkout(
        "remote:mini:workspace:w9",
        "remote:mini:checkout:w9",
        "/tmp/hide-remote",
        Some(rf_pane),
    );
    remote_ck.tabs[0]
        .panes
        .push(pane(remote_ok, "/tmp/hide-remote"));
    runtime.snapshot.status.remote.push(RemoteStatusSnapshot {
        target_id: "mini".to_owned(),
        state: "connected".to_owned(),
        message: None,
        session: Some(RemoteSessionSnapshot {
            workspaces: vec![workspace(
                "remote:mini:workspace:w9",
                "Remote",
                "/tmp/hide-remote",
                vec![remote_ck],
            )],
            agents: Vec::new(),
            active_tab_ids: Default::default(),
            focused_workspace_id: None,
            focused_checkout_id: None,
            focused_tab_id: None,
            focused_pane_id: None,
            pane_layouts: Vec::new(),
            pane_hook_tokens: Default::default(),
            issue_tokens: Default::default(),
            issue_links: Default::default(),
        }),
        files: RemoteFileListSnapshot::idle(),
        catalog: Default::default(),
        unreachable_since_unix_ms: None,
    });
    let live: HashSet<String> = [remote_failed.to_owned(), remote_ok.to_owned()]
        .into_iter()
        .collect();
    let active: HashSet<String> = live.clone();
    runtime.reconcile_remote_terminal_panes("mini", &live, &active);
    let attaches = terminals.attaches();
    assert_eq!(
        attaches,
        vec![(remote_ok.to_owned(), false)],
        "only the healthy remote pane may attach"
    );
}

/// ReconnectPane on a failed restored pane routes through Engine::retry_failed_pane
/// (for both a local pane and a connected device's pane), deduplicates while in
/// flight, and attaches manually once the retry succeeds.
#[test]
fn reconnect_pane_on_failed_pane_retries_engine_and_attaches_for_local_and_remote_panes() {
    use crate::engine::fake::{FakeEngine, reply};
    use std::sync::mpsc::channel;

    let (gate_tx, gate_rx) = channel::<()>();
    let gate_rx = Arc::new(Mutex::new(gate_rx));
    let local_fake = {
        let gate_rx = Arc::clone(&gate_rx);
        FakeEngine::start(move |method, params| match method {
            "retry_failed_pane" => {
                assert_eq!(params["pane"], "w1:p1");
                let _ = gate_rx.lock().unwrap().recv();
                reply(())
            }
            other => panic!("unexpected local engine call: {other}"),
        })
    };
    let remote_fake = FakeEngine::start(|method, params| match method {
        "retry_failed_pane" => {
            assert_eq!(params["pane"], "w9:p1");
            reply(())
        }
        other => panic!("unexpected remote engine call: {other}"),
    });

    let shared = SharedRuntime::new(runtime());
    let terminals = {
        let mut rt = shared.lock().unwrap();
        let terminals = record_terminals(&mut rt);
        rt.install_worker_context(shared.weak(), crate::handle::ChangeNotifier::noop());
        rt.live = Some(live::LiveContext {
            runtime: shared.weak(),
            ..local_fake.live()
        });
        rt.install_remote_control(RemoteControlContext::new(
            "mini",
            remote_fake.engine(),
            shared.weak(),
            crate::handle::ChangeNotifier::noop(),
        ));

        let mut local_failed = pane("w1:p1", "/tmp/hide-retry-local");
        local_failed.failed_terminal_id = Some("terminal-local".into());
        rt.snapshot.navigator.workspaces = vec![workspace(
            "w1",
            "Local",
            "/tmp/hide-retry-local",
            vec![checkout(
                "w1",
                "ck1",
                "/tmp/hide-retry-local",
                Some(local_failed),
            )],
        )];

        let remote_id = "remote:mini:pane:w9:p1";
        let mut remote_failed = pane(remote_id, "/tmp/hide-retry-remote");
        remote_failed.failed_terminal_id = Some("terminal-remote".into());
        rt.snapshot.status.remote.push(RemoteStatusSnapshot {
            target_id: "mini".to_owned(),
            state: "connected".to_owned(),
            message: None,
            session: Some(RemoteSessionSnapshot {
                workspaces: vec![workspace(
                    "remote:mini:workspace:w9",
                    "Remote",
                    "/tmp/hide-retry-remote",
                    vec![checkout(
                        "remote:mini:workspace:w9",
                        "remote:mini:checkout:w9",
                        "/tmp/hide-retry-remote",
                        Some(remote_failed),
                    )],
                )],
                agents: Vec::new(),
                active_tab_ids: Default::default(),
                focused_workspace_id: None,
                focused_checkout_id: None,
                focused_tab_id: None,
                focused_pane_id: None,
                pane_layouts: Vec::new(),
                pane_hook_tokens: Default::default(),
                issue_tokens: Default::default(),
                issue_links: Default::default(),
            }),
            files: RemoteFileListSnapshot::idle(),
            catalog: Default::default(),
            unreachable_since_unix_ms: None,
        });
        terminals
    };

    let reconnect = |pane_id: &str| {
        serde_json::to_vec(&serde_json::json!({
            "schema_version": SCHEMA_VERSION,
            "kind": "reconnect_pane",
            "payload": { "pane_id": pane_id }
        }))
        .unwrap()
    };

    // Local failed pane: first click starts retry (setting snapshot retrying=true),
    // second click while in-flight is deduplicated.
    assert!(shared.lock().unwrap().dispatch_json(&reconnect("w1:p1")));
    {
        let rt = shared.lock().unwrap();
        let snap = rt
            .snapshot
            .terminal
            .panes
            .iter()
            .find(|p| p.pane_id == "w1:p1")
            .expect("terminal pane snapshot created on retry");
        assert!(snap.retrying, "retrying must be true while retry runs");
        assert_eq!(snap.retry_error, None);
    }
    assert!(
        !shared.lock().unwrap().dispatch_json(&reconnect("w1:p1")),
        "duplicate click while retry is in flight must be ignored"
    );
    assert!(
        terminals.attaches().is_empty(),
        "must not attach before engine retry completes"
    );
    gate_tx.send(()).unwrap();
    wait(&shared, "local pane retry completion", |rt| {
        !rt.failed_pane_retries.contains("w1:p1")
    });
    {
        let rt = shared.lock().unwrap();
        let snap = rt
            .snapshot
            .terminal
            .panes
            .iter()
            .find(|p| p.pane_id == "w1:p1")
            .unwrap();
        assert!(!snap.retrying);
        assert_eq!(snap.retry_error, None);
    }
    assert_eq!(terminals.attaches(), vec![("w1:p1".to_owned(), true)]);
    assert_eq!(local_fake.calls().len(), 1);

    // Failed retry stores a pane-local retry_error on TerminalPaneSnapshot
    // without setting a global status.last_error.
    {
        let mut rt = shared.lock().unwrap();
        rt.snapshot.status.last_error = None;
        rt.ingest_failed_pane_retry(
            "w1:p1",
            Err(crate::engine::EngineError::Refused {
                code: "holder_start_failed".to_owned(),
                message: "folder missing".to_owned(),
            }),
        );
        let snap = rt
            .snapshot
            .terminal
            .panes
            .iter()
            .find(|p| p.pane_id == "w1:p1")
            .unwrap();
        assert!(!snap.retrying);
        assert!(
            snap.retry_error
                .as_deref()
                .is_some_and(|msg| msg.contains("folder missing")),
            "retry_error must carry the pane-local failure reason: {:?}",
            snap.retry_error
        );
        assert!(
            rt.snapshot.status.last_error.is_none(),
            "failed retry must not pollute global status.last_error"
        );
    }

    // Connected device failed pane: routes to device engine with un-scoped pane id and attaches.
    let remote_id = "remote:mini:pane:w9:p1";
    assert!(shared.lock().unwrap().dispatch_json(&reconnect(remote_id)));
    wait(&shared, "remote pane retry completion", |rt| {
        !rt.failed_pane_retries.contains(remote_id)
    });
    assert_eq!(terminals.attaches(), vec![(remote_id.to_owned(), true)]);
    assert_eq!(remote_fake.calls().len(), 1);
}

/// A phone shows only what happened to the pane it has open, so the failure
/// names its pane.
#[test]
fn a_nodes_terminal_failure_names_its_pane() {
    let mut runtime = runtime();
    runtime.ingest_terminal_reports(vec![TerminalReport::Error {
        pane: "remote:mini:pane:w1:p1".to_owned(),
        kind: "terminal.input_unconfirmed".to_owned(),
        message: "fixture".to_owned(),
    }]);
    let error = serde_json::to_value(&runtime.snapshot.status.last_error).unwrap();
    assert_eq!(error["kind"], "terminal.input_unconfirmed");
    assert_eq!(error["pane_id"], "remote:mini:pane:w1:p1");
}

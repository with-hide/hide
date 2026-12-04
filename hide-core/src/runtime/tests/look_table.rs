//! Every way the operator looks at this machine against each feature that
//! reads the look, as one table (mission-116's inventory, ADR 0063): a row's
//! read (A), a View to look at on the Workspace (B), the tab in front of
//! Desk's desk (C) and agent sleep's "on screen" (H). Each cell builds the
//! feature's own fixture, puts the screens in the row's state through the
//! events hided and the shell send, and reads what the feature decided.
//!
//! The two levels hold on every screen (PRD unseen-agent-views D-07): a row
//! is read while its screen shows, a View and Desk's tab are seen only while
//! a screen that shows holds the keyboard. A paired machine's view of this
//! one is a screen like this machine's own windows (ADR 0063). The cells
//! this change moved are B and C (and so the desktop notice, D) on a view
//! holding the keyboard (R5), and H while the window shows another computer
//! (R3), unless a paired machine's view of this one is seated (R3 with R6),
//! or shows this machine's work there (R7); the mission plan's first
//! reveal (G x R3) is the page's own, in `web/src/PaneMissionChip.test.tsx`.
//! What a view's keyboard is, its tile's own focus, is the desktop's
//! (`desktop/src/main/browser.ts`, `tileHasKeyboard`); here it is what hided
//! tells the core with the views.
//! A machine no window of its own reports for (R9) still counts its own
//! screen as shown, so its cells assert today's answer as a known follow-up
//! (`Cell::FollowUp`).

use super::desk_own_desk::{agent_open, desk_runtime_with_other};
use super::read_on_look::{
    DEVICE, T1, T2, device, device_session, local_two_tabs, origins, pane_id, two_finished_tabs,
    unread,
};
use super::remote_views::{event, guest, row};
use super::unseen_views::{fixture, key, keyboard, open};
use super::*;
use crate::runtime::look::LookScreen;
use serde_json::{Value, json};

/// The ways of looking (the inventory's rows).
#[derive(Clone, Copy, Debug)]
enum Way {
    /// R1: a window of this machine shows its own screen and holds the
    /// keyboard.
    OwnKeyboard,
    /// R2: a window of this machine shows its own screen behind other apps.
    OwnBehind,
    /// R3: every window of this machine shows another computer's screen.
    OwnShowsAnotherComputer,
    /// R4: a device of this machine in front, its own keyboard on its pane.
    DeviceInFront,
    /// R5: a paired machine shows this machine's screen in its tile, which
    /// holds the keyboard; no window of this machine (the Mac mini).
    ViewKeyboard,
    /// R6: the same tile with the keyboard elsewhere.
    ViewBehind,
    /// R3 with R6: every window of this machine shows another computer's
    /// screen, its keyboard there, while a paired machine's view of this one
    /// is seated with the keyboard elsewhere. Only the view shows this
    /// machine, so this is the row that holds the view's half of "a screen
    /// shows" (`any_shows`) for H; R5 and R6 leave this machine's own
    /// windows on its own screen.
    ViewBesideAnotherComputer,
    /// R7: a window of this machine shows a paired screen that shows this
    /// machine's work there.
    ShownThere,
    /// R8: a phone has the agent open; no window of this machine reports.
    Phone,
    /// R9: no window of this machine and no view: a pane chosen on its own
    /// screen before the last window went.
    NoWindow,
    /// R10: a tool's focus after a view's choice ended.
    Tool,
}

/// What a cell expects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cell {
    /// The feature counts it as the operator's look.
    Counts,
    /// It does not.
    Not,
    /// No such case, for the reason given.
    None(&'static str),
    /// Today's answer, `true` when the feature counts it, kept though the
    /// one model would answer otherwise: a known follow-up, for the reason
    /// given.
    FollowUp(bool, &'static str),
}

use Cell::{Counts, FollowUp, Not};
use Way::*;

/// R9: while no window of this machine reports, hided keeps the screen it
/// last told and a launch starts at this machine's own (`hided/src/demand.rs`,
/// `OwnWindows`), so its own screen counts as shown with nobody looking.
const NO_WINDOW_COUNTS_AS_SHOWN: &str = "while no window reports, this machine's own screen counts as shown \
     (`ScreenDemand` keeps the last report, a launch starts at own): pages that never report and \
     the e2e fixtures, which drive a daemon with no window, rely on it, so changing it needs its own \
     decision (ADR 0063)";

const NO_KEYBOARD_FROM_A_TOOL: &str =
    "a tool sends no window_focus: hided refuses it (`what_the_daemon_sends_no_client_may`)";

/// The table: each way of looking with what A, B, C and H decide.
const TABLE: [(Way, [Cell; 4]); 11] = [
    (OwnKeyboard, [Counts, Counts, Counts, Counts]),
    (OwnBehind, [Counts, Not, Not, Counts]),
    (OwnShowsAnotherComputer, [Not, Not, Not, Not]),
    (DeviceInFront, [Counts, Counts, Counts, Counts]),
    (ViewKeyboard, [Counts, Counts, Counts, Counts]),
    (ViewBehind, [Counts, Not, Not, Counts]),
    (ViewBesideAnotherComputer, [Counts, Not, Not, Counts]),
    (
        ShownThere,
        [
            Counts,
            Cell::None(
                "a paired page draws this machine's work as a terminal (`GuestPaneScreen.tsx`), never its Views",
            ),
            Cell::None("a paired page draws no Desk's desk of this machine"),
            Counts,
        ],
    ),
    // A phone shows a View by its own event (`desk_output_seen`), not by
    // its look: B has the phone open the agent that opened the View, and
    // the View stays unseen. Its look wakes no sleeping agent.
    (
        Phone,
        [
            Counts,
            Not,
            Cell::None("a phone draws no Desk's desk"),
            // The tab in front is on screen because no window reports, not
            // because of the phone.
            FollowUp(true, NO_WINDOW_COUNTS_AS_SHOWN),
        ],
    ),
    (
        NoWindow,
        [
            FollowUp(true, NO_WINDOW_COUNTS_AS_SHOWN),
            Not,
            Not,
            FollowUp(true, NO_WINDOW_COUNTS_AS_SHOWN),
        ],
    ),
    (
        Tool,
        [
            Not,
            Cell::None(NO_KEYBOARD_FROM_A_TOOL),
            Cell::None(NO_KEYBOARD_FROM_A_TOOL),
            Cell::None(NO_KEYBOARD_FROM_A_TOOL),
        ],
    ),
];

fn send(runtime: &mut Runtime, kind: &str, payload: Value) {
    runtime.dispatch_json(&event(kind, payload));
}

/// What this machine's windows show, as hided sums them.
fn windows(runtime: &mut Runtime, screen: &str) {
    send(runtime, "window_screen", json!({"screen": screen}));
}

/// This machine's window holding the keyboard on `drawn`, or none.
fn own_keyboard(runtime: &mut Runtime, drawn: Option<&str>) {
    let payload = match drawn {
        Some(screen) => json!({"focused": true, "screen": screen}),
        None => json!({"focused": false}),
    };
    send(runtime, "window_focus", payload);
}

/// The paired machine's view seated, then holding the keyboard on `drawn`
/// or none, as hided tells the core with the views.
fn view(runtime: &mut Runtime, drawn: Option<&str>) {
    send(runtime, "remote_views", json!({"machines": [guest()]}));
    if let Some(screen) = drawn {
        send(
            runtime,
            "remote_views",
            json!({"machines": [guest()], "keyboards": {guest(): screen}}),
        );
    }
}

/// The operator chooses `pane` on `screen`, as a click sends it.
fn choose(runtime: &mut Runtime, pane: &str, screen: LookScreen) {
    runtime.dispatch_json_from(
        &event("focus_pane", json!({"pane_id": pane, "origin": "operator"})),
        screen,
    );
}

/// Puts this machine's screens in `way`'s state, the keyboard drawing
/// `drawn` where the way holds one, and has the operator choose `pane` on the
/// way's screen when given. The device and shown-there ways are each
/// feature's own (`device_way`).
fn look(runtime: &mut Runtime, way: Way, drawn: &str, pane: Option<&str>) {
    let pick = |runtime: &mut Runtime, screen: LookScreen| {
        if let Some(pane) = pane {
            choose(runtime, pane, screen);
        }
    };
    match way {
        OwnKeyboard => {
            windows(runtime, "own");
            own_keyboard(runtime, Some(drawn));
            pick(runtime, LookScreen::Own);
        }
        OwnBehind => {
            windows(runtime, "own");
            own_keyboard(runtime, None);
            pick(runtime, LookScreen::Own);
        }
        OwnShowsAnotherComputer => {
            windows(runtime, "own");
            pick(runtime, LookScreen::Own);
            windows(runtime, "computer");
            // The shell's keyboard report may come before it says it came
            // back; another computer's screen draws nothing here meanwhile.
            own_keyboard(runtime, Some(drawn));
        }
        ViewKeyboard | ViewBehind => {
            own_keyboard(runtime, None);
            view(runtime, matches!(way, ViewKeyboard).then_some(drawn));
            pick(runtime, LookScreen::View(guest()));
        }
        ViewBesideAnotherComputer => {
            windows(runtime, "computer");
            own_keyboard(runtime, Some(drawn));
            view(runtime, None);
            pick(runtime, LookScreen::View(guest()));
        }
        Phone => {
            own_keyboard(runtime, None);
            if let Some(pane) = pane {
                send(runtime, "phone_viewing", json!({"pane_ids": [pane]}));
            }
        }
        // The last window goes: hided lets go of its keyboard and keeps
        // the screen it showed.
        NoWindow => {
            windows(runtime, "own");
            pick(runtime, LookScreen::Own);
            own_keyboard(runtime, None);
        }
        Tool => {
            own_keyboard(runtime, None);
            view(runtime, None);
            if let Some(pane) = pane {
                choose(runtime, pane, LookScreen::View(guest()));
            }
            send(runtime, "remote_views", json!({"machines": []}));
        }
        DeviceInFront | ShownThere => unreachable!("each feature puts a device in its own way"),
    }
}

/// A: the row of the pane the way looks at is read when its next turn ends
/// (`OperatorLook`).
fn rows_read(way: Way) -> bool {
    match way {
        DeviceInFront | ShownThere => {
            let t = super::device_catalog::tree();
            let origin = origins()[0].clone();
            let (mut runtime, _views) = device(origin, false);
            let working = [("t1", "working", 1)];
            runtime.ingest_remote_session(DEVICE, Ok(device_session(&t.main, &working, "t1")));
            windows(&mut runtime, "own");
            if matches!(way, DeviceInFront) {
                runtime.dispatch_json_from(
                    &event("focus_device", json!({"device_id": DEVICE})),
                    LookScreen::Own,
                );
            } else {
                send(
                    &mut runtime,
                    "window_screen",
                    json!({"screen": "computer", "shown_there": [pane_id("t1")]}),
                );
            }
            let done = [("t1", "done", 2)];
            runtime.ingest_remote_session(DEVICE, Ok(device_session(&t.main, &done, "t1")));
            !unread(&runtime, "t1")
        }
        Tool => {
            let path = "/private/tmp/hide-look-table-a-tool";
            let mut runtime = two_finished_tabs(path);
            look(&mut runtime, way, "workspace", Some(T1));
            runtime.dispatch_json(&event(
                "focus_pane",
                json!({"pane_id": T2, "origin": "operator"}),
            ));
            runtime.ingest_session(Ok(local_two_tabs(path, [1, 2])));
            !row(&runtime, T2).0
        }
        way => {
            let path = format!("/private/tmp/hide-look-table-a-{way:?}");
            let mut runtime = two_finished_tabs(&path);
            look(&mut runtime, way, "workspace", Some(T1));
            runtime.ingest_session(Ok(local_two_tabs(&path, [2, 1])));
            !row(&runtime, T1).0
        }
    }
}

/// B: a View an agent opened, the tab in front of the Workspace's desk,
/// is seen (`looked_at_views`).
fn view_seen(way: Way) -> bool {
    if matches!(way, DeviceInFront) {
        return device_view_seen();
    }
    let (_root, runtime) = fixture(false);
    let mut guard = runtime.lock().unwrap();
    own_keyboard(&mut guard, None);
    keyboard(&mut guard, Some("recipient"));
    let opened = open(&mut guard, "recipient", "src/look-table.ts");
    assert!(
        seen(&guard, &key(), &opened) == Some(false),
        "opened unseen"
    );
    // A phone has the agent that opened the View open; no other way
    // chooses a pane here.
    let phone = matches!(way, Phone).then_some("recipient");
    look(&mut guard, way, "workspace", phone);
    guard.sync_workspace_view();
    guard.settle_unseen_views();
    seen(&guard, &key(), &opened).expect("the View stays open")
}

/// B on a device in front: a View of the device's checkout in front of its
/// desk.
fn device_view_seen() -> bool {
    let t = super::device_catalog::tree();
    let (mut runtime, _views) = device(origins()[0].clone(), true);
    runtime.ingest_remote_session(
        DEVICE,
        Ok(device_session(&t.main, &[("t1", "done", 1)], "t1")),
    );
    own_keyboard(&mut runtime, None);
    let front = runtime
        .front_workspace_key()
        .expect("the device's checkout in front");
    assert_eq!(front.0, DEVICE);
    let tab = runtime.front_tab(&front);
    {
        let store = runtime.workspace_views.as_mut().unwrap();
        let entry = store.views.entry(&front.0, &front.1);
        entry.open = true;
        entry.tray_entry(&tab).shown = true;
    }
    let opened = runtime
        .change_view_layout(
            &front,
            &crate::workspace_views::Place::Tray(tab),
            |layout, stamp| {
                let display = layout.new_display(
                    "src/device.ts",
                    crate::view_layout::DisplayKind::File,
                    None,
                    false,
                );
                let id = display.id.clone();
                let area = layout.active_area().id.clone();
                layout.insert(&area, display, stamp)?;
                Ok((id, true))
            },
        )
        .unwrap();
    runtime.mark_view_unseen(&front, &opened);
    assert!(seen(&runtime, &front, &opened) == Some(false), "unseen");
    windows(&mut runtime, "own");
    own_keyboard(&mut runtime, Some("workspace"));
    runtime.sync_workspace_view();
    runtime.settle_unseen_views();
    seen(&runtime, &front, &opened).expect("the View stays open")
}

/// C: the tab in front of Desk's desk, which Desk's agent opened, is seen.
fn desk_tab_seen(way: Way) -> bool {
    let (mut runtime, other, _) = desk_runtime_with_other(&format!("look-table-{way:?}"));
    own_keyboard(&mut runtime, None);
    let file = other.join("plan.md");
    std::fs::write(&file, "plan\n").expect("fixture");
    agent_open(&mut runtime, "r-1", &file).expect("Desk opens a file of a project");
    let desk = runtime.front_desk_key();
    let opened = runtime
        .desk_views()
        .and_then(|layout| layout.active_area().active.clone())
        .expect("the tab in front of Desk's desk");
    assert!(seen(&runtime, &desk, &opened) == Some(false), "unseen");
    if matches!(way, DeviceInFront) {
        // Desk's desk is this machine's, whatever device is in front.
        runtime.set_front_device(Some(DEVICE.into()));
        windows(&mut runtime, "own");
        own_keyboard(&mut runtime, Some("desk"));
    } else {
        look(&mut runtime, way, "desk", None);
    }
    runtime.sync_workspace_view();
    runtime.settle_unseen_views();
    seen(&runtime, &desk, &opened).expect("the tab stays open")
}

/// H: the pane the way looks at is on screen for agent sleep
/// (`agent_sleep_on_screen`).
fn on_screen(way: Way) -> bool {
    match way {
        DeviceInFront | ShownThere => {
            let t = super::device_catalog::tree();
            let in_front = matches!(way, DeviceInFront);
            let (mut runtime, _views) = device(origins()[0].clone(), in_front);
            runtime.ingest_remote_session(
                DEVICE,
                Ok(device_session(&t.main, &[("t1", "done", 1)], "t1")),
            );
            if in_front {
                windows(&mut runtime, "own");
            } else {
                send(
                    &mut runtime,
                    "window_screen",
                    json!({"screen": "computer", "shown_there": [pane_id("t1")]}),
                );
            }
            runtime
                .agent_sleep_on_screen(Some(DEVICE))
                .contains(&pane_id("t1"))
        }
        way => {
            let path = format!("/private/tmp/hide-look-table-h-{way:?}");
            let mut runtime = two_finished_tabs(&path);
            look(&mut runtime, way, "workspace", Some(T1));
            runtime.agent_sleep_on_screen(None).contains(T1)
        }
    }
}

/// Whether `view` of `key` is seen, or none once it is gone.
fn seen(runtime: &Runtime, key: &(String, String), view: &str) -> Option<bool> {
    runtime
        .view_display(key, view)
        .map(|display| display.unseen.is_none())
}

/// A feature that reads the look, by its column's name, with what it
/// decides for a way of looking.
type Feature = (&'static str, fn(Way) -> bool);

/// The whole table, every cell checked and every mismatch named at once.
#[test]
fn every_way_of_looking_counts_the_same_for_every_feature_that_reads_the_look() {
    let features: [Feature; 4] = [
        ("A rows read", rows_read),
        ("B View seen", view_seen),
        ("C Desk's tab seen", desk_tab_seen),
        ("H on screen", on_screen),
    ];
    let mut wrong = Vec::new();
    for (way, cells) in TABLE {
        for ((feature, decide), cell) in features.iter().zip(cells) {
            let wanted = match cell {
                Counts => true,
                Not => false,
                Cell::None(reason) => {
                    assert!(!reason.is_empty(), "{way:?} x {feature}: say why");
                    continue;
                }
                FollowUp(today, reason) => {
                    assert!(!reason.is_empty(), "{way:?} x {feature}: say why");
                    today
                }
            };
            let got = decide(way);
            if got != wanted {
                wrong.push(format!("{way:?} x {feature}: wanted {wanted}, got {got}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

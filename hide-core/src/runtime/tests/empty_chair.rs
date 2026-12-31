//! What this machine's window shows with nobody at it is not read
//! (`runtime/look/away.rs`): what ends once the computer is out of use is
//! news, and what ended before that with no input since is news again.

use super::own_screen::shows;
use super::read_on_look::{
    DEVICE, T1, T2, device, device_session, local_two_tabs, two_finished_tabs, unread,
};
use super::remote_views::{choose, event, guest, row, views};
use super::*;
use crate::links::now_ms;
use crate::runtime::look::LookScreen;
use serde_json::json;

const NEWS: (bool, &str) = (true, "done");
const READ: (bool, &str) = (false, "seen");

/// hided says whether someone sits here and when the last input was.
fn computer(runtime: &mut Runtime, in_use: bool, last_input: Option<u64>) -> bool {
    runtime.dispatch_json(&event(
        "computer_use",
        json!({"in_use": in_use, "last_input_unix_ms": last_input}),
    ))
}

fn is(expected: (bool, &str)) -> (bool, String) {
    (expected.0, expected.1.to_owned())
}

/// The operator chose a pane, its turn ended in front, and the computer
/// went out of use: the end is news when no input came after it, and stays
/// read when one did, or when the host cannot say.
#[test]
fn an_end_in_front_with_no_input_since_is_news_once_the_computer_is_left() {
    for (case, input, expected) in [
        ("nothing since", Some(0), NEWS),
        ("an input since", Some(u64::MAX), READ),
        ("a host that does not say", None, READ),
    ] {
        let path = "/private/tmp/hide-empty-chair";
        let mut runtime = two_finished_tabs(path);
        choose(&mut runtime, T1, LookScreen::Own);
        runtime.ingest_session(Ok(local_two_tabs(path, [2, 1])));
        assert_eq!(row(&runtime, T1), is(READ), "{case}: at the seat");

        computer(&mut runtime, false, input);
        assert_eq!(row(&runtime, T1), is(expected), "{case}");
        // Another report of the same changes nothing.
        assert!(!computer(&mut runtime, false, Some(0)), "{case}");

        runtime.ingest_session(Ok(local_two_tabs(path, [3, 1])));
        assert_eq!(row(&runtime, T1), is(NEWS), "{case}: nobody is there");
        assert!(computer(&mut runtime, true, Some(now_ms())));
        assert_eq!(row(&runtime, T1), is(READ), "{case}: back at the seat");
        assert!(row(&runtime, T2).0, "{case}: never in front");
    }
}

/// Of two ends in front, only the one after the last input goes back.
#[test]
fn what_was_read_before_the_last_input_stays_read() {
    let path = "/private/tmp/hide-empty-chair-input";
    let mut runtime = two_finished_tabs(path);
    choose(&mut runtime, T1, LookScreen::Own);
    runtime.ingest_session(Ok(local_two_tabs(path, [2, 1])));
    let input = now_ms();
    while now_ms() == input {
        std::hint::spin_loop();
    }
    computer(&mut runtime, false, Some(input));
    assert_eq!(row(&runtime, T1), is(READ), "read before the input");

    computer(&mut runtime, true, None);
    let input = now_ms();
    while now_ms() == input {
        std::hint::spin_loop();
    }
    runtime.ingest_session(Ok(local_two_tabs(path, [3, 1])));
    computer(&mut runtime, false, Some(input));
    assert_eq!(row(&runtime, T1), is(NEWS));
}

/// A phone and another machine's view look for themselves: what they had
/// open stays read, and goes on being read while nobody sits here.
#[test]
fn a_phone_and_a_view_look_while_nobody_sits_here() {
    let path = "/private/tmp/hide-empty-chair-elsewhere";
    let phone = |runtime: &mut Runtime, panes: &[&str]| {
        runtime.dispatch_json(&event("phone_viewing", json!({"pane_ids": panes})))
    };
    let mut runtime = two_finished_tabs(path);
    choose(&mut runtime, T1, LookScreen::Own);
    runtime.ingest_session(Ok(local_two_tabs(path, [2, 1])));
    phone(&mut runtime, &[T1]);
    phone(&mut runtime, &[]);
    computer(&mut runtime, false, Some(0));
    assert_eq!(row(&runtime, T1), is(READ), "the phone had it open");

    let mut runtime = two_finished_tabs(path);
    views(&mut runtime, &[guest()]);
    choose(&mut runtime, T1, LookScreen::View(guest()));
    computer(&mut runtime, false, Some(0));
    runtime.ingest_session(Ok(local_two_tabs(path, [2, 1])));
    assert_eq!(row(&runtime, T1), is(READ), "the view shows it");
}

/// A device's agent in front goes back as this machine's does.
#[test]
fn a_device_in_front_of_an_empty_chair_is_news_too() {
    let t = super::device_catalog::tree();
    let (mut runtime, _views) = device(super::read_on_look::origins()[0].clone(), false);
    runtime.ingest_remote_session(
        DEVICE,
        Ok(device_session(&t.main, &[("t1", "working", 1)], "t1")),
    );
    runtime.dispatch_json_from(
        &event("focus_device", json!({"device_id": DEVICE})),
        LookScreen::Own,
    );
    shows(&mut runtime, "own");
    runtime.ingest_remote_session(
        DEVICE,
        Ok(device_session(&t.main, &[("t1", "done", 2)], "t1")),
    );
    assert!(!unread(&runtime, "t1"), "at the seat");
    computer(&mut runtime, false, Some(0));
    assert!(unread(&runtime, "t1"), "nobody saw it end");
}

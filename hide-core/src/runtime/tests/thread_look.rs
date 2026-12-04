//! A pane in front and a Hide Bot thread open at a room's right are read by
//! one look (`look.rs`, `docs/status-model.md`, Hide owns the read axis).

use super::read_on_look::{T1, local_two_tabs, two_finished_tabs};
use super::remote_views::row;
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

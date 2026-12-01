//! Copying the settings of the Hide that opens a server onto that server
//! (mission-121), between two daemons: the guest opens the host, and the
//! host's Settings, shown in a view in the guest's window, ask the guest's
//! core for its settings and write the chosen ones on the host. Both run
//! under fixture homes and state folders of their own.

use serde_json::{Value, json};

use super::remote_view::{daemon_of, host_key, open_view, send, until};
use super::{GUEST, StopOnDrop, Terminal, Window, host_env, pair_by_link};

/// The host's copy from the guest, as a frame's semantic rest carries it.
fn copy_in<'a>(frame: &'a Value, guest: &str) -> Option<&'a Value> {
    let copy = &frame["payload"]["rest"]["status"]["settings_copy"][guest];
    (!copy.is_null()).then_some(copy)
}

fn row<'a>(copy: &'a Value, item: &str) -> &'a Value {
    copy["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["item"] == item)
        .unwrap_or_else(|| panic!("no {item} row: {copy}"))
}

/// A window of the host, which reads the semantic rest.
async fn host_window(running: &hided::RunningDaemon) -> Window {
    Window::open_saying(
        running.port,
        &running.token,
        json!({"client_kind": "web", "snapshot_format": "semantic-rest-v1"}),
    )
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_shown_in_the_window_of_the_hide_that_opens_it_copies_that_hides_chosen_settings()
{
    let root = crate::fixtures::fixture_root("sc");
    let running = hided::start_daemon(host_env(root.path())).await.unwrap();
    let host = Terminal::new(
        root.path().join("host-home"),
        root.path().join("host-state"),
        None,
    );
    let guest = Terminal::new(
        root.path().join("guest-home"),
        root.path().join("guest-state"),
        Some(GUEST),
    );
    let _stop = StopOnDrop(&guest);
    let connected = guest.run(&["connect"]);
    assert!(connected.ok, "the guest daemon: {}", connected.text());
    let (window, host_id, _) = pair_by_link(&running, &host, &guest).await;
    drop(window);
    let (port, token) = daemon_of(&guest);
    let key = host_key(&guest);

    // The guest's own Settings: Mission runs 5 at once, idle agents sleep
    // after 4 hours.
    let mut guest_window = Window::open_at(port, &token, "web").await;
    guest_window
        .send("conductor_settings_set", json!({"concurrency": 5}))
        .await;
    guest_window
        .send("agent_sleep_set", json!({"after_hours": 4}))
        .await;
    // ... and a Claude profile whose variable holds a value that never
    // leaves the guest.
    guest_window
        .send(
            "agent_profile_change",
            json!({"device_id": GUEST, "request_id": "p1", "change": {
                "op": "add", "kind": "claude-code", "name": "work", "account": null,
                "program": null, "env": [["ANTHROPIC_API_KEY", "sk-guest-only-value"]]}}),
        )
        .await;
    guest_window.read_through().await;
    drop(guest_window);

    // The host's view in the guest's window learns, once, which machine's
    // view it is; the host lists that machine as one whose settings it may
    // copy.
    let mut view = open_view(port, &token, &host_id, &key).await;
    let opened = until(&mut view, "the host's snapshot", |frame| {
        frame["type"] == "snapshot"
    })
    .await;
    let viewers: Vec<&Value> = opened
        .iter()
        .filter(|frame| frame["type"] == "viewer")
        .collect();
    let [viewer] = viewers.as_slice() else {
        panic!("one viewer frame: {opened:?}")
    };
    let guest_key = viewer["payload"]["key"].as_str().unwrap().to_owned();
    let snapshot = opened.last().unwrap();
    let peers = snapshot["payload"]["rest"]["navigator"]["peers"]
        .as_array()
        .unwrap();
    let [peer] = peers.as_slice() else {
        panic!("one paired machine: {peers:?}")
    };
    assert_eq!(peer["key"], guest_key.as_str(), "{peer}");
    assert_eq!(peer["settings_copy"], true, "{peer}");
    assert_eq!(peer["opened_by"], "active", "{peer}");

    // The host's own window is no view of the guest: its ask copies nothing.
    let mut own = host_window(&running).await;
    own.send("settings_copy_ask", json!({})).await;
    own.read_through().await;
    drop(own);
    let mut own = host_window(&running).await;
    let shown = own
        .frame("the host's snapshot", |frame| frame["type"] == "snapshot")
        .await;
    assert!(copy_in(&shown, &guest_key).is_none(), "{shown}");
    let sleep_before = shown["payload"]["rest"]["ui_state"]["agent_sleep_after_hours"].clone();
    assert_ne!(sleep_before, 4);
    drop(own);

    // The view asks: each item of the guest's is compared with the host's.
    // It asks again until the guest's node listed the profile it added.
    let deadline = std::time::Instant::now() + super::WITHIN;
    let offered = loop {
        send(&mut view, "settings_copy_ask", json!({})).await;
        let seen = until(&mut view, "the offer", |frame| {
            copy_in(frame, &guest_key).is_some_and(|copy| copy["state"] == "offered")
        })
        .await;
        let offered = copy_in(seen.last().unwrap(), &guest_key).unwrap().clone();
        let text = offered.to_string();
        if text.contains("ANTHROPIC_API_KEY") {
            // The variable crosses by name, never its value.
            assert!(
                !seen
                    .iter()
                    .any(|frame| frame.to_string().contains("sk-guest-only-value"))
            );
            break offered;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no profile offered: {offered}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(200)).await; // wait-ok: the guest's node lists the profile it added on its own worker
    };
    assert_eq!(
        offered["from"]["profiles"],
        json!([{"agent": "claude-code", "name": "work", "variables": ["ANTHROPIC_API_KEY"]}]),
        "{offered}"
    );
    assert_eq!(row(&offered, "mission")["same"], false, "{offered}");
    assert_eq!(row(&offered, "sleep_after")["same"], false, "{offered}");
    assert_eq!(offered["from"]["mission"]["concurrency"], 5, "{offered}");

    // Only Mission is chosen: it is copied, and Sleep after stays the host's.
    send(
        &mut view,
        "settings_copy_apply",
        json!({"items": ["mission"]}),
    )
    .await;
    let seen = until(&mut view, "the copy applied", |frame| {
        copy_in(frame, &guest_key).is_some_and(|copy| copy["state"] == "applied")
    })
    .await;
    let applied = copy_in(seen.last().unwrap(), &guest_key).unwrap().clone();
    assert_eq!(row(&applied, "mission")["outcome"], "copied", "{applied}");
    assert_eq!(row(&applied, "mission")["same"], true, "{applied}");
    assert!(
        row(&applied, "sleep_after")["outcome"].is_null(),
        "{applied}"
    );

    let mut own = host_window(&running).await;
    let shown = own
        .frame("the host's snapshot", |frame| frame["type"] == "snapshot")
        .await;
    let ui = &shown["payload"]["rest"]["ui_state"];
    assert_eq!(ui["conductor_settings"]["concurrency"], 5, "{ui}");
    assert_eq!(ui["agent_sleep_after_hours"], sleep_before, "{ui}");
    drop(own);

    // The profile is made through the host's own node, its variable named
    // with no value, which is what the copy says is left to do there.
    send(
        &mut view,
        "settings_copy_apply",
        json!({"items": ["profiles"]}),
    )
    .await;
    let seen = until(&mut view, "the profile copied", |frame| {
        copy_in(frame, &guest_key).is_some_and(|copy| {
            copy["state"] == "applied" && row(copy, "profiles")["outcome"] == "copied"
        })
    })
    .await;
    let applied = copy_in(seen.last().unwrap(), &guest_key).unwrap().clone();
    assert_eq!(
        applied["follow_ups"],
        json!([{"kind": "profile_variable", "agent": "claude-code", "profile": "work",
            "variable": "ANTHROPIC_API_KEY"}]),
        "{applied}"
    );
}

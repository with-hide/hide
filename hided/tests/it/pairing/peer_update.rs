//! Updating a paired machine's Hide from the machine that opens it while
//! the two are connected (with-hide/hide#3786), between two daemons: the
//! host runs an older official release and its desktop window reports
//! that its app updates itself with no one at it; the guest, which opens
//! it, reads that, asks it to update, and hears how the host's app ended
//! its look, and asks it to keep itself matched. Both run under fixture
//! homes and state folders of their own, and nothing is installed: the
//! host's window stands in for its app and says what its updater did.

use serde_json::{Value, json};

use super::remote_view::{daemon_of, host_key, open_view, send, until};
use super::{GUEST, Ran, StopOnDrop, Terminal, Window, pair_by_link_at};

/// The host's release and the guest's newer one.
const OLD: &str = "1.3.2";
const NEW: &str = "1.4.1";

/// The guest's one paired machine, as `hide device list --json` answers it.
fn host_row(guest: &Terminal) -> Value {
    let peers = guest.peers();
    let [peer] = peers.as_slice() else {
        panic!("one paired machine: {peers:?}")
    };
    peer.clone()
}

/// The host's row of the guest, in a snapshot the host's window got.
fn guest_row(frame: &Value) -> Option<&Value> {
    frame["payload"]["rest"]["navigator"]["peers"]
        .as_array()?
        .iter()
        .find(|peer| peer["device_id"] == GUEST)
}

/// Where the host's app stands, as its desktop window reports it.
async fn app_says(window: &mut Window, phase: &str) {
    window
        .send(
            "pairing_app_update",
            json!({"request_id": phase, "phase": phase, "unattended": true}),
        )
        .await;
    assert_eq!(window.result("app_update").await["ok"], true);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_machine_updates_an_older_machine_it_opens_and_hears_how_its_app_ended_the_update() {
    let root = crate::fixtures::fixture_root("pu");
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
    let _stop_host = StopOnDrop(&host);
    let _stop_guest = StopOnDrop(&guest);
    for (terminal, version, order) in [(&host, OLD, "40"), (&guest, NEW, "41")] {
        let started = Ran::of(
            terminal
                .command(&["connect"])
                .env(hided::env::HIDE_BUILD_VERSION_OVERRIDE, version)
                .env(hided::env::HIDE_BUILD_ORDER_OVERRIDE, order)
                .output()
                .unwrap(),
        );
        assert!(started.ok, "{version}: {}", started.text());
    }
    let (port, token) = daemon_of(&host);
    let (window, host_id, _) = pair_by_link_at(port, &token, &host, &guest).await;
    drop(window);

    // Until the host's app says anything, the guest reads an older official
    // Hide that only a person there updates, and may not ask it.
    let row = guest
        .peer_becomes("what the host told of its Hide", |peer| {
            peer["hide"]["tells"] == true
        })
        .await;
    assert_eq!(
        row["hide"],
        json!({"version": OLD, "older": true, "takes": "manual", "auto_match": false, "tells": true}),
        "{row}"
    );
    guest
        .run(&["device", "update", &host_id, "--json"])
        .refused("update_not_asked");

    // The host's app updates itself: the guest hears it and asks.
    let mut app = Window::open_at(port, &token, "desktop").await;
    app_says(&mut app, "idle").await;
    guest
        .peer_becomes("an app that updates itself", |peer| {
            peer["hide"]["takes"] == "auto"
        })
        .await;
    let asked = guest.run(&["device", "update", &host_id, "--json"]);
    assert!(asked.ok, "{}", asked.text());
    assert_eq!(host_row(&guest)["update"], "there_asked");

    // The ask stands on the host as the guest's row says `here_asked`,
    // which the host's app follows; its look finds nothing newer, and the
    // guest hears so.
    let mut own = Window::open_at(port, &token, "web").await;
    let shown = own
        .frame("the ask on the host", |frame| {
            frame["type"] == "snapshot"
                && guest_row(frame).is_some_and(|row| row["update"] == "here_asked")
        })
        .await;
    assert_eq!(guest_row(&shown).unwrap()["connected"], true);
    app_says(&mut app, "checking").await;
    app_says(&mut app, "idle").await;
    guest
        .peer_becomes("the answer", |peer| peer["update"] == "update_none_newer")
        .await;

    // An ask made while the app already looks joins that look and hears
    // how it ended.
    app_says(&mut app, "checking").await;
    let asked = guest.run(&["device", "update", &host_id, "--json"]);
    assert!(asked.ok, "{}", asked.text());
    assert_eq!(host_row(&guest)["update"], "there_asked");
    app_says(&mut app, "idle").await;
    guest
        .peer_becomes("the joined look's answer", |peer| {
            peer["update"] == "update_none_newer"
        })
        .await;

    // Asked again, the app downloads it and restarts into it: the guest
    // reads that the host updates.
    let asked = guest.run(&["device", "update", &host_id, "--json"]);
    assert!(asked.ok, "{}", asked.text());
    app_says(&mut app, "downloading").await;
    app_says(&mut app, "ready").await;
    guest
        .peer_becomes("the update under way", |peer| peer["update"] == "updating")
        .await;

    // Its installer fails before the app quits: the guest hears that the
    // installer failed, which is a line of its 내 차례, and may ask
    // again; the next restart is a new attempt, which can fail again.
    let (guest_port, guest_token) = daemon_of(&guest);
    let mut guest_own = Window::open_at(guest_port, &guest_token, "web").await;
    for attempt in ["first", "again"] {
        app_says(&mut app, "install_failed").await;
        guest
            .peer_becomes(attempt, |peer| peer["update"] == "update_install_failed")
            .await;
        if attempt == "first" {
            guest_own
                .frame("the failure among the guest's lines", |frame| {
                    frame["type"] == "snapshot"
                        && frame["payload"]["rest"]["navigator"]["devices"]
                            .as_array()
                            .is_some_and(|devices| {
                                devices.iter().any(|device| {
                                    device["agent_scope"]["peer_updates"]
                                        .as_array()
                                        .is_some_and(|lines| {
                                            lines.iter().any(|line| {
                                                line["update"] == "update_install_failed"
                                            })
                                        })
                                })
                            })
                })
                .await;
        }
        let asked = guest.run(&["device", "update", &host_id, "--json"]);
        assert!(asked.ok, "{attempt}: {}", asked.text());
        assert_eq!(host_row(&guest)["update"], "there_asked");
        // The app's restart for the ask clears its failure.
        app_says(&mut app, "ready").await;
        guest
            .peer_becomes("the new attempt under way", |peer| {
                peer["update"] == "updating"
            })
            .await;
    }

    // The guest asks the host to keep itself matched; the host keeps the
    // choice and tells it back.
    let mut guest_window = {
        let (port, token) = daemon_of(&guest);
        Window::open_at(port, &token, "web").await
    };
    guest_window
        .send(
            "pairing_auto_match",
            json!({"request_id": "m1", "device": host_id, "on": true}),
        )
        .await;
    assert_eq!(guest_window.result("auto_match").await["ok"], true);
    guest
        .peer_becomes("the host keeps itself matched", |peer| {
            peer["hide"]["auto_match"] == true
        })
        .await;
    let saved = std::fs::read_to_string(
        hide_kit::layout::peers(&root.path().join("host-state")).join("auto-match"),
    )
    .unwrap();
    assert_eq!(saved.trim(), "on");

    // The host's own Settings › About reads the choice from its core; the
    // guest's view of the host turns it off there, as the host's own window
    // would, and the guest hears it. Asking a third machine stays the host's
    // own windows'.
    let mut own = Window::open_at(port, &token, "web").await;
    own.frame("the host's own choice in its snapshot", |frame| {
        frame["type"] == "snapshot"
            && frame["payload"]["rest"]["navigator"]["own_updates"]
                == json!({"takes": "auto", "auto_match": true})
    })
    .await;
    let (guest_port, guest_token) = daemon_of(&guest);
    let mut view = open_view(guest_port, &guest_token, &host_id, &host_key(&guest)).await;
    send(
        &mut view,
        "pairing_auto_match_here",
        json!({"request_id": "v1", "on": false}),
    )
    .await;
    until(&mut view, "the view's answer", |frame| {
        frame["type"] == "pairing_result" && frame["payload"]["ok"] == true
    })
    .await;
    guest
        .peer_becomes("the host no longer keeps itself matched", |peer| {
            peer["hide"]["auto_match"] == false
        })
        .await;
    send(
        &mut view,
        "pairing_auto_match",
        json!({"request_id": "v2", "device": GUEST, "on": true}),
    )
    .await;
    until(&mut view, "the refusal", |frame| {
        frame["type"] == "refused" && frame["payload"]["kind"] == "pairing_auto_match"
    })
    .await;

    // The report lives as long as the window that made it: a later window
    // reports, the earlier one closing changes nothing, and the later one
    // closing answers the ask its app had not begun and takes the update
    // back to a person there.
    let mut later = Window::open_at(port, &token, "desktop").await;
    app_says(&mut later, "idle").await;
    drop(app);
    let asked = guest.run(&["device", "update", &host_id, "--json"]);
    assert!(asked.ok, "{}", asked.text());
    assert_eq!(host_row(&guest)["update"], "there_asked");
    assert_eq!(host_row(&guest)["hide"]["takes"], "auto");
    drop(later);
    let row = guest
        .peer_becomes("the window gone", |peer| peer["hide"]["takes"] == "manual")
        .await;
    assert_eq!(row["update"], Value::Null, "{row}");
}

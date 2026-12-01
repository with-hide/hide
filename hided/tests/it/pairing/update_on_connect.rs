//! The first connection to a machine whose Hide this machine switched and
//! which runs an older build (with-hide/hide#3181): updating that Hide is a
//! step of the connection, so the connection opens once, after the update,
//! and no attempt of it is thrown away by the update's restart.
//!
//! Every process is real: the host's account runs an older build's core,
//! started by its login item's stand-in (`HIDE_CORE_STARTER=fixture`) from
//! a re-signed copy of this build in its install root, behind a real `sshd`;
//! the guest runs a shipped copy of this build that names itself newer, with
//! the peer records a switch over that login leaves (`Host::started`,
//! written as `released_ssh_host` writes them). The guest's daemon starts,
//! as after an install, and dials its host.
//!
//! The guest's build is placed in the host's install root for it before
//! the guest asks for its node (`guest_work::place_build`), since a
//! development build is larger than a build a host takes over the
//! connection.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use hide_platform::fs::{Access, atomic};
use serde_json::Value;

use super::guest_work::{Machine, PROGRAMS, free_port, place_build};
use super::released_ssh_host::{GRANT, GRANTS, GUEST_SECRET, HOST_SECRET, hex, machine_key};
use super::{GUEST, Terminal};
use crate::support::remote_delivery::{Environment, read, wait_within};
use crate::support::shipped;
use crate::support::sshd::Sshd;

/// The machine id the host's core runs under.
const HOST: &str = "update-host";

/// The release the host's core names, and the guest's newer one.
const OLD: &str = "1.2.11";
const NEW: &str = "1.2.13";

/// The version folder of the host's core in its install root.
const OLD_FOLDER: &str = "00000000000000a1";

/// How long the whole first connection may take: an update over SSH, the
/// core's restart and the node's start.
const CONNECTS_WITHIN: Duration = Duration::from_secs(240);

/// The guest's `peers/known.json` after a switch through the login
/// `studio`, with the host's direct address.
fn known(port: u16) -> String {
    serde_json::json!({
        "version": 2,
        "hosts": [{
            "key": hex(&HOST_SECRET),
            "device": HOST,
            "name": "Mac Studio",
            "chosen_name": "studio",
            "grant": GRANT,
            "state": "active",
            "candidates": [{ "ip": format!("127.0.0.1:{port}") }],
            "started": { "ssh": "studio" },
        }],
    })
    .to_string()
}

/// A copy of `built` at `at` that is another build of it: on macOS
/// re-signed under another identifier, elsewhere with bytes after its image.
fn other_build(built: &Path, at: &Path) {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::copy(built, at).unwrap();
    if cfg!(target_os = "macos") {
        let signed = Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-", "--identifier"])
            .arg("dev.hide.update-on-connect-old-build")
            .arg(at)
            .status()
            .unwrap();
        assert!(signed.success(), "codesign could not re-sign the copy");
    } else {
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new().append(true).open(at).unwrap();
        file.write_all(b"\0hide update-on-connect old build\0")
            .unwrap();
    }
}

/// The rows of `state`'s diagnostic log whose kind is one of `kinds`.
fn logged(state: &Path, kinds: &[&str]) -> Vec<Value> {
    let text = String::from_utf8(read(&state.join("Logs/core.jsonl")).unwrap_or_default())
        .unwrap_or_default();
    text.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|row| {
            row["kind"]
                .as_str()
                .is_some_and(|kind| kinds.contains(&kind))
        })
        .collect()
}

/// The host's core while the test runs: the old build's, until an update
/// replaces it; ended with the test.
struct OldCore(Child);

impl Drop for OldCore {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "the system's sshd, two daemons and a shipped build; the remote mailbox lane runs it"]
async fn the_first_connection_to_an_older_hide_this_machine_started_opens_once_after_its_update() {
    let root = crate::fixtures::fixture_root("uc");
    let at = |name: &str| root.path().join(name);
    let environment = Environment::new(&at("e"), None).unwrap();
    let built = Path::new(env!("CARGO_BIN_EXE_hided")).parent().unwrap();
    std::fs::create_dir(at("p")).unwrap();
    for name in PROGRAMS {
        assert!(
            built.join(name).is_file(),
            "build this worktree's programs first (scripts/verify-cargo.sh cli): no {name}"
        );
        shipped::place(&built.join(name), &at("p").join(name), &environment).unwrap();
    }
    let port = free_port();
    let direct = format!("127.0.0.1:{port}");

    // The host's account: a fixture HOME this test owns, so a core an update
    // starts there ends with the test.
    let (host_home, host_state) = (at("hh"), at("h"));
    let _owner = crate::fixtures::own_fixture_home(&host_home);
    hide_platform::fs::private::create_dir_all(&host_state).unwrap();
    let host = Terminal::new(host_home.clone(), host_state.clone(), Some(HOST));
    let old_daemon = hide_kit::layout::core_root(&host_home)
        .join(OLD_FOLDER)
        .join(format!("hided{}", std::env::consts::EXE_SUFFIX));
    other_build(&at("p").join("hided"), &old_daemon);

    // The peer records a switch through `studio` left on both machines.
    let fill = |text: &str| {
        text.replace("GUEST_KEY", &hex(&GUEST_SECRET))
            .replace("GUEST_DEVICE", GUEST)
            .replace("GRANT", GRANT)
    };
    machine_key(&host_state, &HOST_SECRET, HOST);
    atomic::write_file(
        &hide_kit::layout::peer_grants(&host_state),
        fill(GRANTS).as_bytes(),
        Access::Private,
    )
    .unwrap();
    let (guest_home, guest_state) = (at("gh"), at("g"));
    hide_platform::fs::private::create_dir_all(&guest_state).unwrap();
    machine_key(&guest_state, &GUEST_SECRET, GUEST);
    atomic::write_file(
        &hide_kit::layout::peer_known(&guest_state),
        known(port).as_bytes(),
        Access::Private,
    )
    .unwrap();
    let guest_key = hide_peer::key::MachineKey::from_secret(&GUEST_SECRET).public();
    place_build(&at("p"), &host_state, &guest_key);

    // The old build's core, as the host's login item starts it.
    std::fs::write(hide_kit::layout::keep_alive(&host_state), "").unwrap();
    let log = std::fs::File::create(at("old-core.log")).unwrap();
    let mut start = host.command_of(&old_daemon, &["core-login", "--state-dir"]);
    start
        .arg(&host_state)
        .env("HIDE_PEER_DIRECT", &direct)
        .env("HIDE_IDLE_SECS", "3600")
        .env(hided::env::HIDE_CORE_STARTER, "fixture")
        .env(hided::env::HIDE_BUILD_VERSION_OVERRIDE, OLD)
        .env(hided::env::HIDE_BUILD_ORDER_OVERRIDE, "1")
        .stdout(Stdio::from(log.try_clone().unwrap()))
        .stderr(Stdio::from(log));
    let _old = OldCore(start.spawn().unwrap());
    wait_within("the old core", super::WITHIN, || {
        Ok(host.state.join("hided.json").exists().then_some(()))
    })
    .unwrap();

    // What a login to the host's account finds: its home, its state folder,
    // its starter and the newer build's name for what runs there.
    let ssh = Sshd::start(
        &at("sshd"),
        &[
            (hided::env::HOME.into(), host_home.clone().into()),
            ("HIDE_STATE_DIR".into(), host_state.clone().into()),
            (hided::env::HIDE_MACHINE_ID.into(), HOST.into()),
            (hided::env::HIDE_CORE_STARTER.into(), "fixture".into()),
            (hided::env::HIDE_BUILD_VERSION_OVERRIDE.into(), NEW.into()),
            (hided::env::HIDE_BUILD_ORDER_OVERRIDE.into(), "2".into()),
            ("HIDE_PEER_DIRECT".into(), direct.clone().into()),
            ("HIDE_IDLE_SECS".into(), "3600".into()),
            (
                "XDG_CONFIG_HOME".into(),
                host_home.join("xdg-config").into(),
            ),
            (
                "HIDE_TAILSCALE_BIN".into(),
                host_home.join("no-tailscale").into(),
            ),
            ("HIDE_RELAY_URL".into(), "ws://127.0.0.1:9/ws".into()),
        ],
    )
    .unwrap();

    // The guest, newer, starts as after an install.
    std::fs::create_dir_all(guest_home.join("own")).unwrap();
    let guest = Machine {
        terminal: Terminal::new(guest_home.clone(), guest_state.clone(), Some(GUEST)),
        hide: at("p").join("hide"),
        direct: "127.0.0.1:0".to_owned(),
        project: guest_home.join("own"),
        account: vec![
            (hided::env::HIDE_BUILD_VERSION_OVERRIDE.into(), NEW.into()),
            (hided::env::HIDE_BUILD_ORDER_OVERRIDE.into(), "2".into()),
        ],
    };
    std::fs::create_dir_all(guest_home.join(".ssh")).unwrap();
    std::fs::write(guest_home.join(".ssh/config"), ssh.client_config("studio")).unwrap();
    let started = Instant::now();
    guest.ran(&["connect"]);

    // The host is a device of the guest's core once its node there answers.
    let screen = guest.screen();
    let mut last = Value::Null;
    wait_within("the guest's node on its host", CONNECTS_WITHIN, || {
        last = screen.snapshot()?;
        let ready = last
            .pointer("/navigator/devices")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .any(|row| row["id"] == HOST && row["host"]["state"] == "ready");
        Ok(ready.then_some(()))
    })
    .unwrap_or_else(|error| panic!("{error:#}: {}", last["navigator"]["devices"]));
    let first_ready = started.elapsed();
    // The update ends, and the connection stands on what it left.
    let mut ended = Vec::new();
    wait_within("the update's end", CONNECTS_WITHIN, || {
        ended = logged(&guest_state, &["raise.done", "raise.failed"]);
        Ok((!ended.is_empty()).then_some(()))
    })
    .unwrap();
    let update_ended = started.elapsed();
    wait_within(
        "the guest's node on its host, after the update",
        CONNECTS_WITHIN,
        || {
            last = screen.snapshot()?;
            let ready = last
                .pointer("/navigator/devices")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .any(|row| row["id"] == HOST && row["host"]["state"] == "ready");
            let node_ready = logged(&guest_state, &["host.establish_stage"])
                .iter()
                .filter(|row| row["stage"] == "ready")
                .count();
            // Ready on a node whose link came after the update's end.
            Ok(
                (ready
                    && logged(&guest_state, &["host.retry_scheduled", "host.closed"]).is_empty()
                    || ready && node_ready > 1)
                    .then_some(()),
            )
        },
    )
    .unwrap_or_else(|error| panic!("{error:#}: {}", last["navigator"]["devices"]));
    let connected = started.elapsed();
    eprintln!(
        "first ready: {:.1} s, update ended: {:.1} s, settled: {:.1} s",
        first_ready.as_secs_f64(),
        update_ended.as_secs_f64(),
        connected.as_secs_f64()
    );

    // What the guest's core recorded of the way there.
    let rows = logged(
        &guest_state,
        &[
            "raise.started",
            "raise.done",
            "raise.failed",
            "host.closed",
            "host.retry_scheduled",
            "host.establish_stage",
            "peer_dial.step",
            "host.attempt_started",
            "host.connect_failed",
        ],
    );
    eprintln!(
        "first connection: {:.1} s\n{}",
        connected.as_secs_f64(),
        rows.iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    );
    let host_rows = |kind: &str| -> usize {
        rows.iter()
            .filter(|row| {
                row["kind"] == kind
                    && row["target"]
                        .as_str()
                        .is_some_and(|target| target.ends_with(HOST))
            })
            .count()
    };
    let readies = rows
        .iter()
        .filter(|row| row["kind"] == "host.establish_stage" && row["stage"] == "ready")
        .count();
    let updated = rows
        .iter()
        .any(|row| row["kind"] == "raise.done" && row["raised"] == "Updated");
    assert!(updated, "the host's Hide was not updated: {rows:#?}");
    assert_eq!(
        (host_rows("host.closed"), host_rows("host.retry_scheduled")),
        (0, 0),
        "the update threw an attempt of the connection away: {rows:#?}"
    );
    assert_eq!(readies, 1, "the node was started more than once: {rows:#?}");
}

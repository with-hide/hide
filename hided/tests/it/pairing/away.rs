//! A paired machine that goes away is waited for, not retried (ADR 0047, a
//! paired machine that is away): two daemons of a shipped copy of this
//! build pair over loopback with no relay, as in `guest_work`, and the host
//! goes away twice, once with its Hide stopped and once with every process
//! of it stopped as in a sleep (`fault_run`). While the connection the
//! pairing keeps is down, the guest's core starts no attempt of its own, so
//! the host's device reads not connected and never connecting, as the
//! operator's screen draws it; each time the connection is back, the core
//! dials the host at once and its device is ready again.
//!
//! Before this rule the core tried such a machine again every minute, each
//! try reading connecting for ten seconds and ending as a failure, which a
//! Mac asleep with a short wake every quarter hour turned into a ready and a
//! failure per wake.

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::json;

use super::GUEST;
use super::Terminal;
use super::fault_run::{processes_of, signal};
use super::guest_work::{Machine, PROGRAMS, WITHIN, free_port, pair, place_build};
use crate::support::remote_delivery::{Environment, successful, wait_within};
use crate::support::shipped;

/// The machine id the host daemon runs under.
const HOST: &str = "away-host";

/// How long the host stays away once the guest reads it not connected:
/// longer than the minute the core's own retries wait at most, so a core
/// that still retried would show connecting meanwhile.
const AWAY_FOR: Duration = Duration::from_secs(75);

/// The host's device as the guest's screen draws it: its link's state.
fn host_state(guest: &Machine) -> Option<String> {
    let snapshot = guest.screen().snapshot().ok()?;
    snapshot
        .pointer("/navigator/devices")?
        .as_array()?
        .iter()
        .find(|row| row["id"] == HOST)?["host"]["state"]
        .as_str()
        .map(str::to_owned)
}

/// Whether the guest's connection to its host is up, as its device list
/// says.
fn connected(guest: &Machine) -> bool {
    let listed = guest.run(&["device", "list", "--json"]);
    listed.ok
        && listed.json()["value"]["peers"]
            .as_array()
            .and_then(|peers| peers.first())
            .is_some_and(|peer| peer["connected"] == true)
}

/// The attempts the guest's core started for its host, as its diagnostic
/// log counts them.
fn attempts(guest: &Machine) -> usize {
    let log = guest.terminal.state.join("Logs").join("core.jsonl");
    let target = format!("\"target\":\"peer:{HOST}\"");
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.contains("\"kind\":\"host.establish_stage\"") && line.contains(&target))
        .count()
}

/// How the host goes away and comes back.
#[derive(Clone, Copy, Debug)]
enum Away {
    /// Its Hide stops, and starts again.
    Stopped,
    /// Every process of it stops and continues, as in a sleep.
    Asleep,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "two daemons and a shipped build; the remote mailbox lane runs it"]
async fn a_paired_machine_that_is_away_is_waited_for_and_opened_again_each_time_it_is_back() {
    let root = crate::fixtures::fixture_root("ha");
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
    let machine = |home: &str, state: &str, id: &'static str, direct: String| {
        hide_platform::fs::private::create_dir_all(&at(state)).unwrap();
        let project = at(home).join("own");
        std::fs::create_dir_all(&project).unwrap();
        let mut init = environment.command("/usr/bin/git");
        init.args(["-c", "init.defaultBranch=main", "-C"])
            .arg(&project)
            .args(["init", "-q"]);
        successful(init).unwrap();
        std::fs::write(at(home).join(".zshrc"), "PS1='away> '\n").unwrap();
        Machine {
            terminal: Terminal::new(at(home), at(state), Some(id)),
            hide: at("p").join("hide"),
            direct,
            project,
            account: Vec::new(),
        }
    };
    let _owners = [at("hh"), at("gh")].map(|home| crate::fixtures::own_fixture_home(&home));
    // The host keeps its port, so the guest finds it again after it starts
    // anew.
    let host = machine("hh", "h", HOST, format!("127.0.0.1:{}", free_port()));
    let guest = machine("gh", "g", GUEST, "127.0.0.1:0".to_owned());
    let key = hide_peer::key::MachineKey::load_or_create(
        &hide_kit::layout::machine_key(&guest.terminal.state),
        GUEST,
    )
    .unwrap()
    .0
    .public();
    host.ran(&["connect"]);
    guest.ran(&["connect"]);
    host.opens_its_project();
    guest.opens_its_project();
    place_build(&at("p"), &host.terminal.state, &key);
    assert_eq!(pair(&host, &guest).await, HOST);
    wait_within("the host's device to be ready", WITHIN, || {
        Ok((host_state(&guest).as_deref() == Some("ready")).then_some(()))
    })
    .unwrap();

    for away in [Away::Stopped, Away::Asleep, Away::Stopped] {
        let mut stopped = match away {
            Away::Stopped => {
                host.ran(&["stop"]);
                Vec::new()
            }
            Away::Asleep => {
                // Read twice, so a process one of them started just then
                // is stopped too.
                let mut stopped = Vec::new();
                for _ in 0..2 {
                    let now = processes_of(&host);
                    signal(&now, "STOP");
                    stopped.extend(now);
                }
                stopped
            }
        };
        let left = Instant::now();
        wait_within("the guest to read its host not connected", WITHIN, || {
            Ok((!connected(&guest)).then_some(()))
        })
        .unwrap();
        // An attempt the link's end started before the guest read the
        // connection down ends as away.
        wait_within("the guest's attempt to end", WITHIN, || {
            Ok((host_state(&guest).as_deref() != Some("connecting")).then_some(()))
        })
        .unwrap();
        let tried = attempts(&guest);
        let mut states = std::collections::BTreeSet::new();
        let waited = Instant::now();
        while waited.elapsed() < AWAY_FOR {
            if let Some(state) = host_state(&guest) {
                states.insert(state);
            }
            // The host is away for this long: its absence is what is read.
            tokio::time::sleep(Duration::from_secs(1)).await; // wait-ok: the host has been away for the window's length
        }
        let tried_meanwhile = attempts(&guest) - tried;
        match away {
            Away::Stopped => {
                host.ran(&["connect"]);
            }
            Away::Asleep => {
                stopped.sort_unstable();
                stopped.dedup();
                signal(&stopped, "CONT");
            }
        }
        let back = Instant::now();
        wait_within("the guest's connection to its host again", WITHIN, || {
            Ok(connected(&guest).then_some(()))
        })
        .unwrap();
        let connection_back = back.elapsed();
        wait_within("the host's device to be ready again", WITHIN, || {
            Ok((host_state(&guest).as_deref() == Some("ready")).then_some(()))
        })
        .unwrap();
        let ready = back.elapsed();
        eprintln!(
            "away: {}",
            json!({
                "away": format!("{away:?}"),
                "away_s": back.duration_since(left).as_secs(),
                "states_while_away": states,
                "attempts_while_away": tried_meanwhile,
                "connection_back_s": connection_back.as_secs_f64(),
                "ready_s": ready.as_secs_f64(),
            })
        );
        assert!(
            !states.contains("connecting") && tried_meanwhile == 0,
            "the core tried its host while the host was away: {states:?}, {tried_meanwhile} attempts"
        );
        assert_eq!(
            states.into_iter().collect::<Vec<_>>(),
            ["unavailable"],
            "the host's device while it was away"
        );
    }
}

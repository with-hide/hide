//! `hide agent catalog --device` for a paired machine (with-hide/hide#3747):
//! a device that runs a Hide of its own keeps its own Settings, so its
//! agents' switches change on its own screen, and this core hears nothing of
//! that. Its catalog is therefore its own core's, asked over the connection,
//! never what this core last heard from the machine; a machine whose Hide
//! cannot take that ask is refused at once, and a start this core makes
//! there reads the machine's switch again before refusing it.

use super::core_letters::{Pair, mini_key};
use super::*;
use crate::core_calls::Catalog;
use crate::model::KitSnapshot;
use serde_json::{Value, json};

const MINI: &str = "mac-mini";
const WITHIN: Duration = Duration::from_secs(5);

/// A kit report that lists omp installed, switched as `omp_on`.
fn kit(omp_on: bool) -> hide_kit::KitReport {
    let piece = hide_kit::PieceReport {
        state: hide_kit::ComponentState::Installed,
        reason: None,
        why: None,
        location: None,
        settings: None,
    };
    hide_kit::KitReport {
        agents: vec![hide_kit::AgentReport {
            id: "omp".to_owned(),
            label: "omp".to_owned(),
            availability: hide_kit::Availability::Available,
            enabled: omp_on,
            chosen: true,
            skill: piece,
            hook: None,
            update: None,
            doc_url: String::new(),
        }],
        ..Default::default()
    }
}

/// The MacBook's list of paired machines, the Mac mini's hello naming
/// `agent_catalog` when `answers_catalog`, as the daemon tells it.
fn mac_hears(pair: &Pair, answers_catalog: bool) {
    let event = serde_json::to_vec(&json!({
        "schema_version": SCHEMA_VERSION,
        "kind": "peer_machines",
        "payload": { "machines": [{
            "key": mini_key(), "device_id": MINI, "name": "Mac mini",
            "opens": "active", "opened_by": null,
            "connected": true, "path": "direct", "settings_copy": true,
            "agent_catalog": answers_catalog,
            "reason": null, "update": null,
        }]},
    }))
    .unwrap();
    pair.mac.runtime.lock().unwrap().dispatch_json(&event);
}

/// The MacBook's device of the Mac mini, switched from a helper whose last
/// report had omp off, and the Mac mini's own Settings › Agents that turned
/// it on since: what the reporter had.
fn switched_on_there(pair: &Pair) {
    let mut mac = pair.mac.runtime.lock().unwrap();
    let registration = mac
        .snapshot
        .ui_state
        .device_registrations
        .iter_mut()
        .find(|registration| registration.id == MINI)
        .expect("the Mac mini is the MacBook's device");
    registration.origin = crate::model::LinkOrigin::Peer {
        key: mini_key(),
        switched: true,
    };
    // Connected, as the reporter's was, so a catalog read here answers.
    mac.snapshot
        .status
        .remote
        .push(crate::model::RemoteStatusSnapshot {
            target_id: MINI.into(),
            state: "connected".into(),
            message: None,
            files: crate::model::RemoteFileListSnapshot::idle(),
            catalog: Default::default(),
            session: None,
            unreachable_since_unix_ms: None,
        });
    mac.set_kit_state(MINI, KitSnapshot::from_report(&kit(false)));
    drop(mac);
    let mut mini = pair.mini.runtime.lock().unwrap();
    let node = mini.node.to_string();
    mini.ingest_kit_report(&node, &kit(true));
}

/// The MacBook's `hide agent catalog --device mac-mini`, run as hided runs
/// it: planned under the lock, a paired machine's asked off it.
fn catalog_there(pair: &Pair) -> Result<Value, String> {
    let plan = {
        let mut mac = pair.mac.runtime.lock().unwrap();
        let node = mac.node.to_string();
        mac.agent_catalog_plan(&node, Some(MINI), true)?
    };
    match plan {
        Catalog::Answer(answer) => Ok(answer),
        Catalog::Asked(ask) => ask.run(WITHIN),
    }
}

fn omp(catalog: &Value) -> &Value {
    catalog["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == "omp" && item["profile"] == "default")
        .expect("an omp row")
}

/// What the Mac mini's own Settings › Agents draws for omp: its own
/// machine's row of the snapshot its screen reads.
fn omp_on_its_screen(pair: &Pair) -> bool {
    let mini = pair.mini.runtime.lock().unwrap();
    let node = mini.node.to_string();
    mini.snapshot
        .navigator
        .devices
        .iter()
        .find(|device| device.id == node)
        .and_then(|device| device.kit.agents.iter().find(|agent| agent.id == "omp"))
        .map(|agent| agent.enabled)
        .expect("the Mac mini's own row lists omp")
}

/// The report's case: omp switched on in the paired machine's own Settings
/// › Agents reads `enabled: true` in the MacBook's catalog of that device,
/// the value that machine's screen shows, under the id the MacBook knows
/// the device by.
#[test]
fn a_paired_devices_catalog_says_what_its_own_settings_switched() {
    let pair = Pair::start();
    mac_hears(&pair, true);
    switched_on_there(&pair);

    let catalog = catalog_there(&pair).unwrap();
    assert!(omp_on_its_screen(&pair));
    assert_eq!(omp(&catalog)["installed"], true, "{catalog}");
    assert_eq!(omp(&catalog)["enabled"], true, "{catalog}");
    assert_eq!(catalog["machine"], MINI);
}

/// A paired machine whose Hide is a build before the catalog ask is refused
/// at once with `update_needed`, and nothing is answered from what the
/// MacBook last heard of it.
#[test]
fn an_older_paired_hide_is_refused_its_catalog_at_once() {
    let pair = Pair::start();
    mac_hears(&pair, false);
    switched_on_there(&pair);

    assert_eq!(
        catalog_there(&pair).unwrap_err(),
        crate::runtime::agent_catalog::CATALOG_UPDATE_NEEDED
    );
}

/// The Mac mini answers its own catalog only to a machine that opens it:
/// the MacBook, which it does not open, is answered for no machine of the
/// Mac mini's.
#[test]
fn a_machine_answers_its_catalog_only_to_one_that_opens_it() {
    let pair = Pair::start();
    let mut mac = pair.mac.runtime.lock().unwrap();
    assert_eq!(
        mac.core_catalog(&mini_key(), true).unwrap_err(),
        crate::access::MACHINE_NOT_PERMITTED
    );
}

/// The kit report the MacBook keeps of the Mac mini is as old as its last
/// pass there, so a start this core makes there of an agent that report has
/// off asks a pass first and is refused only if the Mac mini's own switch
/// still says off; a device the MacBook runs, which keeps no Settings of its
/// own, is refused at once as before.
#[test]
fn a_start_on_a_paired_device_reads_its_switch_again_before_refusing_it_off() {
    use crate::runtime::start_hook::{HookRefusal, StartHook};
    let pair = Pair::start();
    mac_hears(&pair, true);
    switched_on_there(&pair);
    let mut mac = pair.mac.runtime.lock().unwrap();
    assert_eq!(
        mac.start_hook(MINI, "omp", None),
        StartHook::Pass(HookRefusal::Off)
    );

    let registration = mac
        .snapshot
        .ui_state
        .device_registrations
        .iter_mut()
        .find(|registration| registration.id == MINI)
        .unwrap();
    registration.origin = crate::model::LinkOrigin::Dialed {
        ssh_alias: MINI.to_owned(),
        naming: crate::model::DeviceNaming::Named,
    };
    assert_eq!(
        mac.start_hook(MINI, "omp", None),
        StartHook::Refused(HookRefusal::Off)
    );
}

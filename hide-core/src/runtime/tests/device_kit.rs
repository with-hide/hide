//! A device's install kit as the runtime drives it (PRD device-parity B13,
//! B17, B19, B21-B24): the connection pass, the operator's Reinstall, the
//! consent a device needs first, a call that fails, and removal.

use super::*;
use crate::node_access::{LinkAnswer, LinkError, NodeLink};
use hide_kit::{ComponentId, ComponentReport, ComponentState, KitReport};
use hide_node_link::protocol::{Call, KitAction};
use std::sync::{Arc, Mutex};

pub(super) const DEVICE: &str = "studio";

/// A device helper that answers only kit calls: a set report, and a set
/// removal outcome for `remove`.
pub(super) struct KitDevice {
    calls: Mutex<Vec<(KitAction, String)>>,
    retirement_projects: Mutex<Vec<Vec<String>>>,
    answer: Mutex<Result<KitReport, String>>,
    closed: Mutex<Option<String>>,
    /// When set, an apply or status call waits here until the test lets it
    /// answer, as a slow device would.
    gate: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    /// What it answers for its profiles; with none it refuses the call, as a
    /// node that keeps no profiles does.
    profiles: Mutex<Option<serde_json::Value>>,
    /// What its store answers a `store` or `follow_store` call, as JSON.
    store: Mutex<Result<serde_json::Value, String>>,
}

impl KitDevice {
    pub(super) fn answering(answer: Result<KitReport, String>) -> Arc<Self> {
        Arc::new(Self {
            calls: Mutex::new(Vec::new()),
            retirement_projects: Mutex::new(Vec::new()),
            answer: Mutex::new(answer),
            closed: Mutex::new(None),
            gate: Mutex::new(None),
            profiles: Mutex::new(None),
            store: Mutex::new(Err("no store answer was set".to_owned())),
        })
    }

    /// What its store answers from now on.
    pub(super) fn answer_store(&self, answer: Result<serde_json::Value, String>) {
        *self.store.lock().unwrap() = answer;
    }

    /// A device whose next non-removal call answers only once the returned
    /// sender is used.
    fn held(answer: Result<KitReport, String>) -> (Arc<Self>, std::sync::mpsc::Sender<()>) {
        let (release, gate) = std::sync::mpsc::channel();
        let device = Self::answering(answer);
        *device.gate.lock().unwrap() = Some(gate);
        (device, release)
    }

    pub(super) fn calls(&self) -> Vec<(KitAction, String)> {
        self.calls.lock().unwrap().clone()
    }
}

impl NodeLink for KitDevice {
    fn call(&self, call: Call, _timeout: Duration) -> Result<LinkAnswer, LinkError> {
        if let Call::ProfileList { .. } = call {
            return match &*self.profiles.lock().unwrap() {
                Some(list) => Ok(LinkAnswer::Parsed(list.clone())),
                None => Err(LinkError::Refused(hide_node_link::HostError::new(
                    hide_node_link::ErrorCode::Unsupported,
                    "This node keeps no agent profiles",
                ))),
            };
        }
        let Call::Kit {
            action,
            cli_dir,
            retirement_projects,
        } = call
        else {
            return Err(LinkError::NotConnected("kit calls only".to_owned()));
        };
        let removing = action == KitAction::Remove;
        let store = matches!(action, KitAction::Store { .. } | KitAction::FollowStore);
        self.retirement_projects
            .lock()
            .unwrap()
            .push(retirement_projects);
        self.calls.lock().unwrap().push((action, cli_dir));
        if !removing && let Some(gate) = self.gate.lock().unwrap().take() {
            let _ = gate.recv();
        }
        if store {
            return match &*self.store.lock().unwrap() {
                Ok(answer) => Ok(LinkAnswer::Parsed(answer.clone())),
                Err(reason) => Err(LinkError::Unknown(reason.clone())),
            };
        }
        if removing {
            let removed = hide_node_link::protocol::KitRemoved {
                kit: hide_kit::RemoveReport {
                    components: vec![(ComponentId::Cli, hide_kit::RemoveOutcome::Removed)],
                    agents: Vec::new(),
                },
                helper_root: hide_kit::RemoveOutcome::Removed,
            };
            return Ok(LinkAnswer::Parsed(serde_json::to_value(removed).unwrap()));
        }
        match &*self.answer.lock().unwrap() {
            Ok(report) => Ok(LinkAnswer::Parsed(serde_json::to_value(report).unwrap())),
            Err(reason) => Err(LinkError::Unknown(reason.clone())),
        }
    }

    fn closed_reason(&self) -> Option<String> {
        self.closed.lock().unwrap().clone()
    }

    fn close(&self, reason: &str) {
        *self.closed.lock().unwrap() = Some(reason.to_owned());
    }
}

pub(super) fn report(states: &[(ComponentId, ComponentState)]) -> KitReport {
    KitReport {
        store: None,
        components: states
            .iter()
            .map(|(id, state)| ComponentReport {
                id: *id,
                state: *state,
                reason: None,
                why: None,
                location: Some(format!("/home/me/{}", id.code())),
            })
            .collect(),
        agents: Vec::new(),
        held_for_onboarding: false,
        added_off: Vec::new(),
        legacy_retirement: Default::default(),
        codex_daemon: None,
        codex_daemon_on: None,
        codex_daemon_running: None,
        codex_daemon_unreadable: None,
        codex_capability_unread: None,
        codex_daemon_off: None,
        profiles: Vec::new(),
        refused: None,
    }
}

/// Dispatches one event and answers whether the core would announce a change
/// to the shell for it.
pub(super) fn dispatch(shared: &Mutex<Runtime>, kind: &str, payload: serde_json::Value) -> bool {
    let event =
        serde_json::json!({"schema_version": SCHEMA_VERSION, "kind": kind, "payload": payload});
    shared
        .lock()
        .unwrap()
        .dispatch_json(&serde_json::to_vec(&event).unwrap())
}

/// A registered device with the given consent, optionally connected to
/// `helper`, with the kit workers able to run.
fn device_runtime(
    consent: Option<crate::model::HostConsent>,
    helper: Option<Arc<KitDevice>>,
) -> SharedRuntime {
    let shared = SharedRuntime::new(runtime());
    dispatch(
        &shared,
        "register_device",
        serde_json::json!({ "id": DEVICE, "label": DEVICE, "ssh_alias": DEVICE }),
    );
    {
        let mut runtime = shared.lock().unwrap();
        let registration = runtime
            .snapshot
            .ui_state
            .device_registrations
            .iter_mut()
            .find(|registration| registration.id == DEVICE)
            .unwrap();
        registration.host_consent = consent;
        if let Some(helper) = helper {
            runtime.device_hosts.insert(
                DEVICE.to_owned(),
                hosts::DeviceHost::new(
                    hosts::HostPhase::Ready {
                        host: helper,
                        platform: "macos aarch64".to_owned(),
                        helper_path: Some(
                            "/home/me/.local/share/hide/host-helper/0123456789abcdef/hided"
                                .to_owned(),
                        ),
                        windows_drives: None,
                    },
                    1,
                ),
            );
        }
        runtime.install_worker_context(shared.weak(), crate::handle::ChangeNotifier::noop());
        runtime.refresh_device_snapshots();
    }
    shared
}

fn granted(runtime: &Mutex<Runtime>) -> crate::model::HostConsent {
    runtime.lock().unwrap().new_host_consent()
}

pub(super) fn kit(shared: &Mutex<Runtime>) -> crate::model::KitSnapshot {
    shared
        .lock()
        .unwrap()
        .snapshot()
        .navigator
        .devices
        .iter()
        .find(|device| device.id == DEVICE)
        .expect("device row")
        .kit
        .clone()
}

/// Waits for the device's kit worker to finish what is queued.
#[allow(clippy::disallowed_methods)] // a polling helper: it sleeps between observations of a state, bounded by a deadline
pub(super) fn settle(shared: &Mutex<Runtime>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while shared.lock().unwrap().device_kit_running.contains(DEVICE) {
        assert!(
            Instant::now() < deadline,
            "the device kit worker never finished"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub(super) fn with_consent(helper: Option<Arc<KitDevice>>) -> SharedRuntime {
    let probe = device_runtime(None, None);
    let consent = granted(&probe);
    device_runtime(Some(consent), helper)
}

/// Bootstrap's kit report reaches the row even before a session can be
/// read. A second automatic pass must not repeat its installation effects.
#[test]
fn a_bootstrapped_helpers_report_is_published_without_another_install_pass() {
    let shared = with_consent(None);
    let helper = KitDevice::answering(Err("no second install was requested".to_owned()));
    let mut connected = established(helper.clone(), None);
    connected.kit = Some(Ok(Box::new(installed())));
    {
        let mut runtime = shared.lock().unwrap();
        runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
        runtime.queue_device_kit(DEVICE, KitJob::Status);
        let generation = runtime.device_host_generation(DEVICE);
        runtime.ingest_host_established(
            DEVICE,
            generation,
            Ok(hosts::HostReady::Dialed(Box::new(connected))),
        );
    }
    let state = kit(&shared);
    assert_eq!(
        state
            .components
            .iter()
            .find(|part| part.id == ComponentId::Cli)
            .unwrap()
            .state,
        ComponentState::Installed
    );
    assert!(
        !state.busy,
        "the completed bootstrap queued another automatic install"
    );
    assert!(helper.calls().is_empty());
}

/// B13: a connected device's kit is installed by the connection pass, with
/// the consent's command folder and the registration's engine socket, and its
/// row shows each part the way This Mac's does.
#[test]
fn a_connected_device_shows_its_kit_and_retirement_failure_with_recovery() {
    let mut answer = report(&[
        (ComponentId::Cli, ComponentState::Installed),
        (ComponentId::ClaudeCodeHook, ComponentState::Installed),
        (ComponentId::CodexHook, ComponentState::Absent),
        (ComponentId::CoordinationRetirement, ComponentState::Failed),
    ]);
    let recovery = "remove owned links failed: inspect the link, then retry retirement";
    answer.components.last_mut().unwrap().reason = Some(recovery.to_owned());
    answer.components.last_mut().unwrap().why = Some(hide_kit::PartWhy {
        cause: hide_kit::PartCause::NotChanged,
        value: None,
    });
    let helper = KitDevice::answering(Ok(answer));
    let shared = with_consent(Some(Arc::clone(&helper)));

    shared
        .lock()
        .unwrap()
        .queue_device_kit(DEVICE, KitJob::Apply(hide_kit::Scope::automatic()));
    assert!(kit(&shared).busy, "the row says the install is running");
    settle(&shared);

    assert_eq!(
        helper.calls(),
        vec![(KitAction::Apply, crate::remote::DEFAULT_CLI_DIR.to_owned())]
    );
    let kit = kit(&shared);
    assert!(!kit.busy);
    assert_eq!(kit.unavailable, None);
    assert_eq!(
        kit.components
            .iter()
            .map(|part| (part.id, part.state))
            .collect::<Vec<_>>(),
        vec![
            (ComponentId::Cli, ComponentState::Installed),
            (ComponentId::ClaudeCodeHook, ComponentState::Installed),
            (ComponentId::CodexHook, ComponentState::Absent),
            (ComponentId::CoordinationRetirement, ComponentState::Failed),
        ]
    );
    // The screen gets the cause; the kit's sentence is the log's.
    assert_eq!(
        kit.components
            .last()
            .unwrap()
            .why
            .as_ref()
            .map(|why| why.cause),
        Some(hide_kit::PartCause::NotChanged)
    );
    let wire = serde_json::to_string(&kit).unwrap();
    assert!(!wire.contains(recovery), "{wire}");
    assert!(kit.offers_reinstall);
}

/// B8: Reinstall on a device's row sends only the parts that need it.
#[test]
fn reinstall_on_a_device_retries_failed_retirement_and_restores_removed_hooks() {
    let helper = KitDevice::answering(Ok(report(&[
        (ComponentId::Cli, ComponentState::Installed),
        (ComponentId::ClaudeCodeHook, ComponentState::Removed),
        (ComponentId::CoordinationRetirement, ComponentState::Failed),
    ])));
    let shared = with_consent(Some(Arc::clone(&helper)));
    shared
        .lock()
        .unwrap()
        .queue_device_kit(DEVICE, KitJob::Status);
    settle(&shared);

    dispatch(
        &shared,
        "kit_reinstall",
        serde_json::json!({ "device_id": DEVICE }),
    );
    settle(&shared);
    let calls = helper.calls();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(calls[0].0, KitAction::Status);
    assert_eq!(
        calls[1].0,
        KitAction::Reinstall {
            components: vec![
                ComponentId::ClaudeCodeHook,
                ComponentId::CoordinationRetirement
            ],
            agents_on: Vec::new(),
            agents_off: Vec::new(),
            codex_daemon_off: false,
        }
    );
}

fn agent_report(
    id: &str,
    availability: hide_kit::Availability,
    enabled: bool,
    skill: ComponentState,
) -> hide_kit::AgentReport {
    let piece = |state| hide_kit::PieceReport {
        state,
        reason: None,
        why: None,
        location: None,
    };
    hide_kit::AgentReport {
        id: id.to_owned(),
        label: id.to_owned(),
        availability,
        enabled,
        chosen: false,
        skill: piece(skill),
        hook: None,
        update: None,
        doc_url: "https://example.test/skills".to_owned(),
    }
}

/// Issue #517: an agent's switch on a device's row sends that agent alone,
/// the same press again is already met, an agent that is not set up there has
/// nothing to switch, and Reinstall names only the agents that are on and
/// need it.
#[test]
fn an_agent_switch_on_a_device_sends_the_agent_and_repeats_nothing() {
    use hide_kit::Availability::{Available, NotInstalled};
    let mut answer = report(&[(ComponentId::Cli, ComponentState::Installed)]);
    answer.agents = vec![
        agent_report("omp", Available, false, ComponentState::Off),
        agent_report("grok", NotInstalled, false, ComponentState::Off),
        agent_report("codex", Available, true, ComponentState::Removed),
    ];
    let helper = KitDevice::answering(Ok(answer));
    let shared = with_consent(Some(Arc::clone(&helper)));
    shared
        .lock()
        .unwrap()
        .queue_device_kit(DEVICE, KitJob::Status);
    settle(&shared);
    let kit = kit(&shared);
    assert_eq!(kit.agents.len(), 3);
    assert!(
        kit.offers_reinstall,
        "an agent that is on has a piece removed"
    );

    dispatch(
        &shared,
        "kit_agent_set",
        serde_json::json!({ "device_id": DEVICE, "agent": "omp", "enabled": true }),
    );
    settle(&shared);
    dispatch(
        &shared,
        "kit_agent_set",
        serde_json::json!({ "device_id": DEVICE, "agent": "grok", "enabled": true }),
    );
    dispatch(
        &shared,
        "kit_agent_set",
        serde_json::json!({ "device_id": DEVICE, "agent": "omp", "enabled": false }),
    );
    settle(&shared);
    dispatch(
        &shared,
        "kit_reinstall",
        serde_json::json!({ "device_id": DEVICE }),
    );
    settle(&shared);

    let actions: Vec<KitAction> = helper.calls().into_iter().map(|call| call.0).collect();
    let agents = |on: &[&str]| KitAction::Reinstall {
        components: Vec::new(),
        agents_on: on.iter().map(|id| (*id).to_owned()).collect(),
        agents_off: Vec::new(),
        codex_daemon_off: false,
    };
    assert_eq!(
        actions,
        vec![
            KitAction::Status,
            agents(&["omp"]),
            // The agent not set up there sent nothing, and this device's
            // report still says omp is off, so switching it off is met.
            agents(&["codex"]),
        ],
        "{actions:?}"
    );
}

/// A pass that ran: it lists the agents, which a refused or failed pass never does.
fn ran(mut report: KitReport) -> KitReport {
    report.agents = vec![agent_report(
        "codex",
        hide_kit::Availability::Available,
        false,
        ComponentState::Off,
    )];
    report
}

fn held_report() -> KitReport {
    let mut report = ran(report(&[(ComponentId::Cli, ComponentState::Installed)]));
    report.held_for_onboarding = true;
    report
}

fn onboarding(shared: &Mutex<Runtime>) -> Option<crate::model::AgentOnboarding> {
    shared.lock().unwrap().snapshot.ui_state.agent_onboarding
}

/// First-run agent choice: this Mac's record decides whether to ask, Apply
/// switches the chosen agents on here and on every device that waits for it,
/// a second Apply is the same intent already met, and a device whose own
/// record waits later gets the choice once on its first report.
#[test]
fn the_first_run_choice_is_asked_once_applied_everywhere_and_remembered_for_later_devices() {
    use crate::model::AgentOnboarding::{Done, Pending};
    let helper = KitDevice::answering(Ok(ran(report(&[(
        ComponentId::Cli,
        ComponentState::Installed,
    )]))));
    let shared = with_consent(Some(Arc::clone(&helper)));
    assert_eq!(onboarding(&shared), None);

    shared
        .lock()
        .unwrap()
        .ingest_kit_report(crate::node::TEST_NODE, &held_report());
    assert_eq!(onboarding(&shared), Some(Pending));
    // A device whose record waits too is not installed to while the Mac asks.
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(DEVICE, &held_report());
    settle(&shared);
    assert!(helper.calls().is_empty());

    dispatch(
        &shared,
        "agent_onboarding_apply",
        serde_json::json!({ "agents": ["codex", "claude-code", "codex"] }),
    );
    settle(&shared);
    assert_eq!(onboarding(&shared), Some(Done));
    assert_eq!(
        shared
            .lock()
            .unwrap()
            .snapshot
            .ui_state
            .agent_onboarding_agents,
        ["claude-code", "codex"]
    );
    let device_calls: Vec<KitAction> = helper.calls().into_iter().map(|call| call.0).collect();
    assert_eq!(
        device_calls,
        vec![KitAction::Reinstall {
            components: Vec::new(),
            agents_on: vec!["claude-code".to_owned(), "codex".to_owned()],
            // agy is on by default and was not chosen, so the answer names it off.
            agents_off: vec!["antigravity".to_owned()],
            codex_daemon_off: false,
        }]
    );
    let local = shared.lock().unwrap().local_kit_pending.clone().unwrap();
    assert_eq!(
        local.agent_on.iter().collect::<Vec<_>>(),
        ["claude-code", "codex"]
    );

    // The device's answered record clears its wait.
    assert!(shared.lock().unwrap().device_first_run_choice.is_empty());

    // The same press again, or a stale client, changes nothing.
    dispatch(
        &shared,
        "agent_onboarding_apply",
        serde_json::json!({ "agents": ["omp"] }),
    );
    settle(&shared);
    assert_eq!(helper.calls().len(), 1);
    assert_eq!(
        shared
            .lock()
            .unwrap()
            .snapshot
            .ui_state
            .agent_onboarding_agents,
        ["claude-code", "codex"]
    );

    // A device whose own first pass held its agents gets the choice once.
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(DEVICE, &held_report());
    settle(&shared);
    assert_eq!(helper.calls().len(), 2);
}

/// A pass with these agents, `held` while its machine's record waits for the
/// first-run choice.
fn pass_with(held: bool, agents: Vec<hide_kit::AgentReport>) -> KitReport {
    let mut pass = report(&[(ComponentId::Cli, ComponentState::Installed)]);
    pass.held_for_onboarding = held;
    pass.agents = agents;
    pass
}

fn device_calls(helper: &KitDevice) -> Vec<KitAction> {
    helper.calls().into_iter().map(|call| call.0).collect()
}

fn first_run_apply(on: &[&str], off: &[&str]) -> KitAction {
    KitAction::Reinstall {
        components: Vec::new(),
        agents_on: on.iter().map(|id| (*id).to_owned()).collect(),
        agents_off: off.iter().map(|id| (*id).to_owned()).collect(),
        codex_daemon_off: false,
    }
}

/// The first-run step offers a switch only for an agent installed on this
/// Mac, so the choice says nothing about one this Mac lacks: a device that
/// has it gets it on, as its own first run would, while an agent this Mac
/// has and the operator left off stays off there. A Windows PC without
/// Codex left a WSL distribution's Codex off, with no skill or hook.
#[test]
fn a_device_gets_the_agents_this_mac_could_not_offer_on() {
    use hide_kit::Availability::{Available, NotInstalled};
    let helper = KitDevice::answering(Ok(ran(report(&[(
        ComponentId::Cli,
        ComponentState::Installed,
    )]))));
    let shared = with_consent(Some(Arc::clone(&helper)));
    shared.lock().unwrap().ingest_kit_report(
        crate::node::TEST_NODE,
        &pass_with(
            true,
            vec![
                agent_report("claude-code", Available, false, ComponentState::Off),
                agent_report("grok", Available, false, ComponentState::Off),
                agent_report("codex", NotInstalled, false, ComponentState::Off),
            ],
        ),
    );
    // The operator leaves Grok off; Codex had no switch.
    dispatch(
        &shared,
        "agent_onboarding_apply",
        serde_json::json!({ "agents": ["claude-code"] }),
    );
    settle(&shared);

    shared.lock().unwrap().ingest_kit_report(
        DEVICE,
        &pass_with(
            true,
            vec![
                agent_report("codex", Available, false, ComponentState::Off),
                agent_report("grok", Available, false, ComponentState::Off),
                agent_report("claude-code", NotInstalled, false, ComponentState::Off),
            ],
        ),
    );
    settle(&shared);
    assert_eq!(
        device_calls(&helper),
        vec![first_run_apply(&["claude-code", "codex"], &["antigravity"])]
    );
}

/// An answer kept from an earlier run is sent only with this Mac's agents
/// known: a device that reports before this Mac's first pass of the run
/// waits for that pass, so an agent the operator left off here is not read
/// as one this Mac lacks. A call that fails leaves the device waiting for its
/// own next report, not for this Mac's next pass, which Settings reads every
/// few seconds.
#[test]
fn a_device_that_reports_before_this_macs_first_pass_waits_for_it() {
    use crate::model::AgentOnboarding::Done;
    use hide_kit::Availability::Available;
    let helper = KitDevice::answering(Err("the device went away".to_owned()));
    let shared = with_consent(Some(Arc::clone(&helper)));
    {
        let mut runtime = shared.lock().unwrap();
        runtime.snapshot.ui_state.agent_onboarding = Some(Done);
        runtime.snapshot.ui_state.agent_onboarding_agents = vec!["claude-code".to_owned()];
    }
    shared.lock().unwrap().ingest_kit_report(
        DEVICE,
        &pass_with(
            true,
            vec![
                agent_report("claude-code", Available, false, ComponentState::Off),
                agent_report("codex", Available, false, ComponentState::Off),
            ],
        ),
    );
    settle(&shared);
    assert!(device_calls(&helper).is_empty());

    let this_mac = pass_with(
        false,
        vec![
            agent_report("claude-code", Available, true, ComponentState::Installed),
            agent_report("codex", Available, false, ComponentState::Off),
        ],
    );
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(crate::node::TEST_NODE, &this_mac);
    settle(&shared);
    let choice = first_run_apply(&["claude-code"], &["antigravity", "codex"]);
    assert_eq!(device_calls(&helper), vec![choice.clone()]);

    shared
        .lock()
        .unwrap()
        .ingest_kit_report(crate::node::TEST_NODE, &this_mac);
    settle(&shared);
    assert_eq!(device_calls(&helper), vec![choice.clone()]);

    shared.lock().unwrap().ingest_kit_report(
        DEVICE,
        &pass_with(
            true,
            vec![agent_report("codex", Available, false, ComponentState::Off)],
        ),
    );
    settle(&shared);
    assert_eq!(device_calls(&helper), vec![choice.clone(), choice]);
}

#[test]
fn a_machine_that_already_had_the_kit_never_asks() {
    use crate::model::AgentOnboarding::Done;
    let shared = with_consent(None);
    shared.lock().unwrap().ingest_kit_report(
        crate::node::TEST_NODE,
        &ran(report(&[(ComponentId::Cli, ComponentState::Installed)])),
    );
    assert_eq!(onboarding(&shared), Some(Done));
}

/// The question is the kit record's: a launch after a quit between the hold
/// and the answer, or after the core's own state was reset, still asks, and
/// an Apply whose record did not save asks again; an Apply whose install is
/// still queued is not undone by a report that was already on its way.
#[test]
fn the_question_comes_back_while_this_macs_record_still_waits() {
    use crate::model::AgentOnboarding::{Done, Pending};
    let shared = with_consent(None);
    let local = crate::node::TEST_NODE;
    // The core thinks the choice was made; the record says it was not.
    shared.lock().unwrap().snapshot.ui_state.agent_onboarding = Some(Done);
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(local, &held_report());
    assert_eq!(onboarding(&shared), Some(Pending));

    dispatch(
        &shared,
        "agent_onboarding_apply",
        serde_json::json!({ "agents": ["codex"] }),
    );
    assert_eq!(onboarding(&shared), Some(Done));
    // A report that was already on its way, while the install is queued.
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(local, &held_report());
    assert_eq!(onboarding(&shared), Some(Done));
    // The install ran and the record did not save.
    shared.lock().unwrap().local_kit_pending = None;
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(local, &held_report());
    assert_eq!(onboarding(&shared), Some(Pending));
}

/// Apply with every tile off is still an answer: the Mac and a waiting device
/// are sent the choice by naming the default agents off, so their records stop
/// waiting, and nothing is installed.
#[test]
fn applying_with_nothing_chosen_answers_the_question_here_and_on_a_waiting_device() {
    use crate::model::AgentOnboarding::Done;
    let shared = with_consent(None);
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(crate::node::TEST_NODE, &held_report());
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(DEVICE, &held_report());
    dispatch(
        &shared,
        "agent_onboarding_apply",
        serde_json::json!({ "agents": [] }),
    );
    assert_eq!(onboarding(&shared), Some(Done));
    let runtime = shared.lock().unwrap();
    assert!(runtime.snapshot.ui_state.agent_onboarding_agents.is_empty());
    let off = |scope: &hide_kit::Scope| scope.agent_off.iter().cloned().collect::<Vec<_>>();
    let local = runtime.local_kit_pending.clone().unwrap();
    assert!(local.agent_on.is_empty());
    assert_eq!(off(&local), ["antigravity", "claude-code", "codex"]);
    let Some(KitJob::Apply(device)) = runtime.device_kit_pending.get(DEVICE) else {
        panic!("the waiting device is sent the answer");
    };
    assert_eq!(off(device), ["antigravity", "claude-code", "codex"]);
}

/// A device that is not connected when Apply is pressed keeps waiting: the
/// choice is queued for it, and when the queued work is lost the next report
/// that still waits sends it again.
#[test]
fn a_device_that_was_not_ready_at_apply_still_receives_the_choice() {
    let shared = with_consent(None);
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(crate::node::TEST_NODE, &held_report());
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(DEVICE, &held_report());
    dispatch(
        &shared,
        "agent_onboarding_apply",
        serde_json::json!({ "agents": ["codex"] }),
    );
    assert!(
        shared
            .lock()
            .unwrap()
            .device_kit_pending
            .contains_key(DEVICE)
    );

    // The queued work is dropped (consent withdrawn, host gone); the device's
    // record still waits, so its next report brings the choice back.
    shared.lock().unwrap().forget_device_kit_work(DEVICE);
    assert!(
        !shared
            .lock()
            .unwrap()
            .device_kit_pending
            .contains_key(DEVICE)
    );
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(DEVICE, &held_report());
    let runtime = shared.lock().unwrap();
    let Some(KitJob::Apply(scope)) = runtime.device_kit_pending.get(DEVICE) else {
        panic!("the device is sent the choice again");
    };
    assert!(scope.agent_on.contains("codex"), "{scope:?}");
}

/// A device whose record will not save keeps reporting that it waits; the
/// choice is sent once and the rest is logged, not queued on every report.
#[test]
fn a_device_that_keeps_waiting_is_sent_the_choice_once() {
    let helper = KitDevice::answering(Ok(held_report()));
    let shared = with_consent(Some(Arc::clone(&helper)));
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(crate::node::TEST_NODE, &held_report());
    dispatch(
        &shared,
        "agent_onboarding_apply",
        serde_json::json!({ "agents": ["codex"] }),
    );
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(DEVICE, &held_report());
    settle(&shared);
    for _ in 0..3 {
        shared
            .lock()
            .unwrap()
            .ingest_kit_report(DEVICE, &held_report());
        settle(&shared);
    }
    let sent = helper
        .calls()
        .into_iter()
        .filter(|call| matches!(call.0, KitAction::Reinstall { .. }))
        .count();
    assert_eq!(sent, 1, "{:?}", helper.calls());
}

#[test]
fn applying_an_agent_hide_does_not_know_is_refused() {
    let shared = with_consent(None);
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(crate::node::TEST_NODE, &held_report());
    dispatch(
        &shared,
        "agent_onboarding_apply",
        serde_json::json!({ "agents": ["not-an-agent"] }),
    );
    assert_eq!(
        onboarding(&shared),
        Some(crate::model::AgentOnboarding::Pending)
    );
    assert_eq!(
        shared
            .lock()
            .unwrap()
            .snapshot()
            .status
            .last_error
            .as_ref()
            .map(|error| error.kind.as_str()),
        Some("kit.unknown_agent")
    );
}

/// B21: a device registered without consent installs nothing, its row says
/// what would install the kit, and Reinstall is refused rather than queued.
#[test]
fn a_device_without_consent_installs_nothing_and_says_why() {
    let shared = device_runtime(None, None);
    let kit = kit(&shared);
    assert_eq!(
        kit.unavailable,
        Some(crate::model::KitUnavailable::NoConsent),
        "{kit:?}"
    );
    dispatch(
        &shared,
        "kit_reinstall",
        serde_json::json!({ "device_id": DEVICE }),
    );
    let runtime = shared.lock().unwrap();
    assert!(!runtime.device_kit_pending.contains_key(DEVICE));
    assert_eq!(
        runtime
            .snapshot()
            .status
            .last_error
            .as_ref()
            .map(|error| error.kind.as_str()),
        Some("kit.unavailable")
    );
}

/// B17: a device whose platform this build does not carry shows why and
/// installs nothing.
#[test]
fn a_device_on_an_unsupported_platform_shows_why() {
    let shared = with_consent(None);
    {
        let mut runtime = shared.lock().unwrap();
        runtime.device_hosts.insert(
            DEVICE.to_owned(),
            hosts::DeviceHost::new(
                hosts::HostPhase::Unsupported(
                    "This Hide build does not include the device helper for Linux x86_64"
                        .to_owned(),
                ),
                1,
            ),
        );
        runtime.refresh_device_snapshots();
    }
    assert_eq!(
        kit(&shared).unavailable,
        Some(crate::model::KitUnavailable::UnsupportedPlatform)
    );
}

/// D-13, B19: a device allowed under contract 2 for the same folders is
/// carried to the whole kit without asking when its connection starts, and
/// keeps the identity it was bound to; one allowed for other folders asks
/// again.
#[test]
fn a_contract_2_consent_is_carried_to_the_kit_on_its_next_connection() {
    let probe = device_runtime(None, None);
    let identity = hide_node_link::device::HostIdentity {
        user: "me".to_owned(),
        hostname: "studio.local".to_owned(),
        port: 22,
        machine_id: None,
        host_key_sha256: "key".to_owned(),
    };
    let mut consent = granted(&probe);
    consent.contract = 2;
    consent.identity = Some(identity.clone());
    let shared = device_runtime(Some(consent.clone()), None);
    assert_eq!(
        shared.lock().unwrap().host_snapshot(DEVICE).consent,
        "granted"
    );
    shared
        .lock()
        .unwrap()
        .start_device_host(DEVICE, hosts::HostAttempt::Background);
    let carried = shared
        .lock()
        .unwrap()
        .snapshot
        .ui_state
        .device_registrations
        .iter()
        .find(|registration| registration.id == DEVICE)
        .and_then(|registration| registration.host_consent.clone())
        .unwrap();
    assert_eq!(carried.contract, crate::remote::HOST_CONSENT_CONTRACT);
    assert_eq!(carried.identity, Some(identity));

    let mut elsewhere = consent;
    elsewhere.helper_root = "~/elsewhere".to_owned();
    let shared = device_runtime(Some(elsewhere), None);
    shared
        .lock()
        .unwrap()
        .start_device_host(DEVICE, hosts::HostAttempt::Background);
    let runtime = shared.lock().unwrap();
    assert_eq!(runtime.host_snapshot(DEVICE).consent, "outdated");
    assert_eq!(
        runtime
            .snapshot
            .ui_state
            .device_registrations
            .iter()
            .find(|registration| registration.id == DEVICE)
            .and_then(|registration| registration.host_consent.as_ref())
            .map(|consent| consent.contract),
        Some(2)
    );
}

/// PRD system-ssh-device-link D-09, B16: a device allowed under contract 3
/// connects without asking, and its first connection binds the consent to
/// the machine that answered as its account, address and port, which from
/// then on is the only one it covers.
#[test]
fn a_contract_3_consent_is_carried_and_bound_to_the_machine_that_answers() {
    let probe = device_runtime(None, None);
    let legacy = hide_node_link::device::HostIdentity {
        user: "me".to_owned(),
        hostname: "studio.local".to_owned(),
        port: 22,
        machine_id: None,
        host_key_sha256: "SHA256:old-host-key".to_owned(),
    };
    let mut consent = granted(&probe);
    consent.contract = 3;
    consent.identity = Some(legacy.clone());
    let shared = device_runtime(Some(consent), None);
    let mut runtime = shared.lock().unwrap();
    assert_eq!(runtime.host_snapshot(DEVICE).consent, "granted");
    runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
    let generation = runtime.device_host_generation(DEVICE);
    let mut connected = established_with_terminals();
    connected.identity.machine_id = Some("4c4c4544-0042".to_owned());
    connected.identity.host_key_sha256 = String::new();
    runtime.ingest_host_established(
        DEVICE,
        generation,
        Ok(hosts::HostReady::Dialed(Box::new(connected))),
    );
    let bound = runtime
        .snapshot
        .ui_state
        .device_registrations
        .iter()
        .find(|registration| registration.id == DEVICE)
        .and_then(|registration| registration.host_consent.clone())
        .unwrap();
    assert_eq!(bound.contract, crate::remote::HOST_CONSENT_CONTRACT);
    let identity = bound.identity.unwrap();
    assert_eq!(identity.machine_id.as_deref(), Some("4c4c4544-0042"));
    assert_eq!(
        identity.host_key_sha256, legacy.host_key_sha256,
        "an older build still recognizes the device"
    );
}

/// PRD hide-home-layout D-12, B20: a device allowed for the old default
/// helper root is not asked again; the connection installs at the new
/// default root and keeps the bound identity. A consent for another root,
/// or a daemon told another root, carries nothing.
#[test]
fn a_consent_for_the_old_default_root_moves_to_the_new_one_without_asking() {
    use hide_kit::layout::{HELPER_ROOT, LEGACY_HELPER_ROOT};
    let probe = device_runtime(None, None);
    let identity = hide_node_link::device::HostIdentity {
        user: "me".to_owned(),
        hostname: "studio.local".to_owned(),
        port: 22,
        machine_id: None,
        host_key_sha256: "key".to_owned(),
    };
    let mut consent = granted(&probe);
    assert_eq!(consent.helper_root, HELPER_ROOT);
    consent.helper_root = LEGACY_HELPER_ROOT.to_owned();
    consent.identity = Some(identity.clone());
    let shared = device_runtime(Some(consent.clone()), None);
    {
        let runtime = shared.lock().unwrap();
        let snapshot = runtime.host_snapshot(DEVICE);
        assert_eq!(snapshot.consent, "granted");
        assert_eq!(snapshot.helper_root.as_deref(), Some(HELPER_ROOT));
    }
    let connecting = shared
        .lock()
        .unwrap()
        .carried_consent(DEVICE, consent.clone());
    assert_eq!(
        connecting.helper_root, HELPER_ROOT,
        "this connection installs at the new root"
    );
    assert_eq!(connecting.identity, Some(identity));
    let saved = shared
        .lock()
        .unwrap()
        .snapshot
        .ui_state
        .device_registrations
        .iter()
        .find(|registration| registration.id == DEVICE)
        .and_then(|registration| registration.host_consent.clone())
        .unwrap();
    assert_eq!(saved.helper_root, HELPER_ROOT);

    let mut elsewhere = consent.clone();
    elsewhere.helper_root = "~/elsewhere".to_owned();
    let shared = device_runtime(Some(elsewhere.clone()), None);
    let kept = shared.lock().unwrap().carried_consent(DEVICE, elsewhere);
    assert_eq!(kept.helper_root, "~/elsewhere");
    assert_eq!(
        shared.lock().unwrap().host_snapshot(DEVICE).consent,
        "outdated"
    );

    // An isolated daemon told its own root asks again for the old default.
    let shared = device_runtime(Some(consent.clone()), None);
    shared.lock().unwrap().host_helper_root = "~/.cache/hide-test/helper".to_owned();
    assert_eq!(
        shared.lock().unwrap().host_snapshot(DEVICE).consent,
        "outdated"
    );
    let kept = shared.lock().unwrap().carried_consent(DEVICE, consent);
    assert_eq!(kept.helper_root, LEGACY_HELPER_ROOT);
}

/// A kit call that fails on a device never read says why on its row, and
/// the row stops saying it is working.
#[test]
fn a_failed_kit_call_on_an_unread_device_says_why() {
    let helper = KitDevice::answering(Err("The device did not answer in time".to_owned()));
    let shared = with_consent(Some(helper));
    shared
        .lock()
        .unwrap()
        .queue_device_kit(DEVICE, KitJob::Apply(hide_kit::Scope::automatic()));
    settle(&shared);
    let kit = kit(&shared);
    assert!(!kit.busy);
    assert_eq!(
        kit.unavailable,
        Some(crate::model::KitUnavailable::Unreadable),
        "{kit:?}"
    );
}

/// B10: Check again shows a read under way until an answer lands, and the
/// core announces that flip so the shell pulls it before the answer; an answer
/// that is a failure leaves the report the device last gave and says only a
/// code, and the next read that lands clears it.
#[test]
fn check_again_shows_a_read_under_way_and_a_failed_one_as_a_code_beside_the_last_report() {
    let (helper, release) =
        KitDevice::held(Ok(report(&[(ComponentId::Cli, ComponentState::Installed)])));
    let shared = with_consent(Some(Arc::clone(&helper)));
    let announced = dispatch(&shared, "kit_check", serde_json::json!({}));
    assert!(
        announced,
        "the shell pulls a snapshot only when the core announces one, so the flip must be announced"
    );
    let queued = kit(&shared);
    assert!(queued.checking, "the read is queued");
    assert_eq!(serde_json::to_value(&queued).unwrap()["checking"], true);
    wait_for("the device read to start", || !helper.calls().is_empty());
    assert!(kit(&shared).checking, "the read is still under way");
    release.send(()).unwrap();
    settle(&shared);
    let read = kit(&shared);
    assert!(!read.checking && read.check_failed.is_none(), "{read:?}");
    assert_eq!(read.components.len(), 1);

    *helper.answer.lock().unwrap() = Err("The device did not answer in time".to_owned());
    dispatch(&shared, "kit_check", serde_json::json!({}));
    settle(&shared);
    let failed = kit(&shared);
    assert!(!failed.checking, "{failed:?}");
    assert_eq!(
        failed.check_failed,
        Some(crate::model::KitCheckFailure::ReadFailed)
    );
    assert_eq!(failed.components, read.components, "the last report stays");
    assert!(
        failed.unavailable.is_none(),
        "a list exists, so no blanket reason"
    );
    let wire = serde_json::to_value(&failed).unwrap();
    assert_eq!(wire["check_failed"], "read_failed");
    assert!(
        !wire.to_string().contains("did not answer"),
        "words stay in the log"
    );

    *helper.answer.lock().unwrap() = Ok(report(&[(ComponentId::Cli, ComponentState::Installed)]));
    dispatch(&shared, "kit_check", serde_json::json!({}));
    settle(&shared);
    assert!(kit(&shared).check_failed.is_none());
}

/// with-hide/hide-private#661: Codex on the device had not trusted Hide's
/// hook. Only a pass asks Codex again, so once the operator has approved
/// the hooks in Codex, Check again runs one and the Codex hook row leaves
/// Failed; a trusted hook is only read again.
#[test]
fn check_again_after_codex_trusts_the_hook_clears_its_failure() {
    // The Codex hook part and Codex's row, as a pass reports them.
    let codex_report = |state, cause: Option<hide_kit::PartCause>| {
        let why = cause.map(|cause| hide_kit::PartWhy { cause, value: None });
        let mut report = report(&[(ComponentId::CodexHook, state)]);
        report.components[0].why = why.clone();
        let mut codex = agent_report(
            "codex",
            hide_kit::Availability::Available,
            true,
            ComponentState::Installed,
        );
        codex.hook = Some(hide_kit::PieceReport {
            state,
            reason: None,
            why,
            location: None,
        });
        report.agents = vec![codex];
        report
    };
    let helper = KitDevice::answering(Ok(codex_report(
        ComponentState::Failed,
        Some(hide_kit::PartCause::CodexUntrusted),
    )));
    let shared = with_consent(Some(Arc::clone(&helper)));
    dispatch(&shared, "kit_check", serde_json::json!({}));
    settle(&shared);
    let codex = |kit: &crate::model::KitSnapshot| {
        kit.components
            .iter()
            .find(|part| part.id == ComponentId::CodexHook)
            .map(|part| part.state)
    };
    assert_eq!(codex(&kit(&shared)), Some(ComponentState::Failed));

    // The operator chose Trust all in Codex there.
    *helper.answer.lock().unwrap() = Ok(codex_report(ComponentState::Installed, None));
    let before = helper.calls().len();
    dispatch(&shared, "kit_check", serde_json::json!({}));
    settle(&shared);
    assert_eq!(helper.calls()[before].0, KitAction::Apply);
    assert_eq!(codex(&kit(&shared)), Some(ComponentState::Installed));

    let before = helper.calls().len();
    dispatch(&shared, "kit_check", serde_json::json!({}));
    settle(&shared);
    assert_eq!(helper.calls()[before].0, KitAction::Status);
}

fn registered(shared: &Mutex<Runtime>) -> bool {
    shared
        .lock()
        .unwrap()
        .snapshot
        .ui_state
        .device_registrations
        .iter()
        .any(|registration| registration.id == DEVICE)
}

/// B23: removing a connected device takes Hide's kit off it on its own
/// helper connection, which closes once that is done.
#[test]
fn removing_a_connected_device_takes_its_kit_off_and_then_closes_the_helper() {
    let helper = KitDevice::answering(Ok(report(&[])));
    let shared = with_consent(Some(Arc::clone(&helper)));
    dispatch(
        &shared,
        "remove_device",
        serde_json::json!({ "device_id": DEVICE }),
    );
    assert!(!registered(&shared), "the registration goes at once");
    settle(&shared);

    assert_eq!(
        helper
            .calls()
            .into_iter()
            .map(|(action, ..)| action)
            .collect::<Vec<_>>(),
        vec![KitAction::Remove]
    );
    assert_eq!(helper.closed_reason().as_deref(), Some("device removed"));
    assert!(!shared.lock().unwrap().device_kit_removing(DEVICE));
}

/// Two registrations that reach one account on one machine (two engine
/// servers there) share its hooks, `hide` link and helper root, so removing
/// one leaves the kit for the other and only closes its own helper.
#[test]
fn removing_one_of_two_registrations_of_the_same_account_keeps_the_kit() {
    let legacy = |hostname: &str| hide_node_link::device::HostIdentity {
        user: "me".to_owned(),
        hostname: hostname.to_owned(),
        port: 22,
        machine_id: None,
        host_key_sha256: "SHA256:studio".to_owned(),
    };
    removing_one_keeps_the_kit_for(legacy("studio.local"), legacy("10.0.0.7"));
}

/// The same account when one consent was carried to the machine id it
/// answered with and the other is still from before contract 4: the kept
/// host key says they are one install, so removing the carried one leaves
/// what the other still uses.
#[test]
fn a_carried_consent_and_a_legacy_one_for_the_same_account_keep_the_kit() {
    let legacy = hide_node_link::device::HostIdentity {
        user: "me".to_owned(),
        hostname: "10.0.0.7".to_owned(),
        port: 22,
        machine_id: None,
        host_key_sha256: "SHA256:studio".to_owned(),
    };
    let carried = hide_node_link::device::HostIdentity {
        hostname: "studio.local".to_owned(),
        machine_id: Some("m-studio".to_owned()),
        ..legacy.clone()
    };
    removing_one_keeps_the_kit_for(carried, legacy);
}

fn removing_one_keeps_the_kit_for(
    own: hide_node_link::device::HostIdentity,
    twin_identity: hide_node_link::device::HostIdentity,
) {
    let helper = KitDevice::answering(Ok(report(&[])));
    let shared = with_consent(Some(Arc::clone(&helper)));
    {
        let mut runtime = shared.lock().unwrap();
        let registrations = &mut runtime.snapshot.ui_state.device_registrations;
        let device = registrations
            .iter_mut()
            .find(|registration| registration.id == DEVICE)
            .unwrap();
        device.host_consent.as_mut().unwrap().identity = Some(own);
        let mut twin = device.clone();
        twin.id = "studio-second".to_owned();
        twin.origin = crate::model::LinkOrigin::Dialed {
            ssh_alias: "studio-by-address".to_owned(),
            naming: crate::model::DeviceNaming::Named,
        };
        twin.host_consent.as_mut().unwrap().identity = Some(twin_identity);
        twin.label = "Studio, second".to_owned();
        registrations.push(twin);
        runtime.refresh_device_snapshots();
    }
    // The removal confirmation reads this to say the kit stays.
    assert_eq!(
        kit(&shared).shares_account_with.as_deref(),
        Some("Studio, second")
    );
    dispatch(
        &shared,
        "remove_device",
        serde_json::json!({ "device_id": DEVICE }),
    );
    settle(&shared);

    assert!(!registered(&shared));
    assert!(helper.calls().is_empty(), "{:?}", helper.calls());
    assert_eq!(helper.closed_reason().as_deref(), Some("device removed"));
    assert!(!shared.lock().unwrap().device_kit_removing(DEVICE));
}

/// A device removed while its install call is still running on the device:
/// the removal runs after that call, and the call's late answer brings no
/// kit state back, so the same id added again starts unread.
#[test]
#[allow(clippy::disallowed_methods)] // a bounded poll inside the test: it sleeps between observations of a state, bounded by a deadline
fn an_install_answer_that_arrives_after_removal_brings_nothing_back() {
    let (helper, release) =
        KitDevice::held(Ok(report(&[(ComponentId::Cli, ComponentState::Installed)])));
    let shared = with_consent(Some(Arc::clone(&helper)));
    shared
        .lock()
        .unwrap()
        .queue_device_kit(DEVICE, KitJob::Apply(hide_kit::Scope::automatic()));
    let deadline = Instant::now() + Duration::from_secs(5);
    while helper.calls().is_empty() {
        assert!(Instant::now() < deadline, "the install call never started");
        std::thread::sleep(Duration::from_millis(5));
    }
    dispatch(
        &shared,
        "remove_device",
        serde_json::json!({ "device_id": DEVICE }),
    );
    release.send(()).unwrap();
    settle(&shared);

    assert_eq!(
        helper
            .calls()
            .into_iter()
            .map(|(action, ..)| action)
            .collect::<Vec<_>>(),
        vec![KitAction::Apply, KitAction::Remove]
    );
    let runtime = shared.lock().unwrap();
    assert!(!runtime.device_kit_removing(DEVICE));
    assert_eq!(
        runtime.kit_state(DEVICE),
        crate::model::KitSnapshot::default()
    );
}

/// B24: a device removed while its helper is not connected loses only its
/// registration; nothing is sent, and adding it again later installs the
/// whole kit on its next connection.
#[test]
fn removing_a_device_whose_helper_is_not_connected_sends_nothing() {
    let shared = with_consent(None);
    dispatch(
        &shared,
        "remove_device",
        serde_json::json!({ "device_id": DEVICE }),
    );
    assert!(!registered(&shared));
    let runtime = shared.lock().unwrap();
    assert!(!runtime.device_kit_removing(DEVICE));
    assert!(!runtime.device_kit_running.contains(DEVICE));
}

/// A device added again while its kit is still coming off waits to connect,
/// so the removal cannot delete what the new connection installs.
#[test]
fn a_device_added_again_during_its_removal_waits_to_connect() {
    let shared = with_consent(None);
    let mut runtime = shared.lock().unwrap();
    runtime.device_kit_removing.insert(DEVICE.to_owned());
    runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
    let host = runtime.host_snapshot(DEVICE);
    assert_eq!(host.state, "unavailable");
    assert!(
        host.message
            .as_deref()
            .is_some_and(|message| message.contains("still taking its kit off")),
        "{host:?}"
    );
}

#[test]
fn retirement_inspection_takes_registered_checkouts_on_their_own_device() {
    let mut runtime = runtime();
    for (device, path) in [
        (crate::node::TEST_NODE, "/local-checkout"),
        (DEVICE, "/device-checkout"),
        ("other", "/other-checkout"),
    ] {
        runtime.snapshot.ui_state.workspace_registrations.push(
            crate::model::WorkspaceRegistration {
                id: format!("{device}-project"),
                device_id: device.into(),
                path: path.into(),
                ..Default::default()
            },
        );
    }
    runtime.snapshot.navigator.workspaces.push(workspace(
        "local-project",
        crate::node::TEST_NODE,
        "/local-checkout",
        vec![checkout(
            "local-project",
            "linked",
            "/local-linked-checkout",
            None,
        )],
    ));
    let mut unregistered = workspace(
        "incidental",
        "incidental",
        "/pane-only",
        vec![checkout("incidental", "pane", "/pane-only", None)],
    );
    unregistered.registered = false;
    runtime.snapshot.navigator.workspaces.push(unregistered);
    assert_eq!(
        runtime.retirement_projects(crate::node::TEST_NODE),
        ["/local-checkout", "/local-linked-checkout"]
    );
    assert_eq!(runtime.retirement_projects(DEVICE), ["/device-checkout"]);
    assert_eq!(
        runtime.retirement_projects("unregistered"),
        Vec::<String>::new()
    );
}

#[test]
fn device_kit_worker_sends_only_its_registered_checkout_paths() {
    let helper = KitDevice::answering(Ok(report(&[])));
    let shared = with_consent(Some(Arc::clone(&helper)));
    {
        let mut runtime = shared.lock().unwrap();
        for (device, path) in [
            (crate::node::TEST_NODE, "/local-checkout"),
            (DEVICE, "/device-checkout"),
            ("other", "/other-checkout"),
        ] {
            runtime.snapshot.ui_state.workspace_registrations.push(
                crate::model::WorkspaceRegistration {
                    id: format!("{device}-project"),
                    device_id: device.into(),
                    path: path.into(),
                    ..Default::default()
                },
            );
        }
        runtime.queue_device_kit(DEVICE, KitJob::Status);
    }
    settle(&shared);
    assert_eq!(
        *helper.retirement_projects.lock().unwrap(),
        [vec!["/device-checkout".to_owned()]]
    );
}

/// Reinstall repairs what is on: an out-of-date hook part of an agent that is
/// switched off is not offered one, because the pass would refuse it.
#[test]
fn reinstall_is_not_offered_for_the_hook_part_of_an_agent_that_is_off() {
    use hide_kit::Availability::Available;
    let snapshot = |enabled| {
        let mut answer = report(&[(ComponentId::ClaudeCodeHook, ComponentState::Outdated)]);
        answer.agents = vec![agent_report(
            "claude-code",
            Available,
            enabled,
            ComponentState::Installed,
        )];
        crate::model::KitSnapshot::from_report(&answer)
    };
    assert!(snapshot(true).offers_reinstall);
    assert!(!snapshot(false).offers_reinstall);
}

/// The latest intent wins (engineering rule 11): a switch pressed while an
/// earlier press is still queued replaces it, and the same press twice is one.
/// The device's worker is held in a read while the switches are pressed, so
/// what they queue waits behind it; a free worker took the queue before the
/// test read it (issue 689).
#[test]
fn the_latest_agent_switch_wins_over_one_still_queued() {
    use hide_kit::Availability::Available;
    let mut answer = report(&[(ComponentId::Cli, ComponentState::Installed)]);
    answer.agents = vec![agent_report("omp", Available, false, ComponentState::Off)];
    let helper = KitDevice::answering(Ok(answer));
    let shared = with_consent(Some(Arc::clone(&helper)));
    shared
        .lock()
        .unwrap()
        .queue_device_kit(DEVICE, KitJob::Status);
    settle(&shared);
    let (release, gate) = std::sync::mpsc::channel();
    *helper.gate.lock().unwrap() = Some(gate);
    shared
        .lock()
        .unwrap()
        .queue_device_kit(DEVICE, KitJob::Status);
    wait_for("the held read to start", || helper.calls().len() == 2);

    let press = |enabled| {
        dispatch(
            &shared,
            "kit_agent_set",
            serde_json::json!({ "device_id": DEVICE, "agent": "omp", "enabled": enabled }),
        );
    };
    // The device reports omp off, so a lone "off" would be met; with "on"
    // queued first it is not, and the later "off" replaces the queued "on".
    press(true);
    press(true);
    press(false);
    {
        let runtime = shared.lock().unwrap();
        let Some(KitJob::Apply(scope)) = runtime.device_kit_pending.get(DEVICE) else {
            panic!("work stays queued");
        };
        assert!(scope.agent_off.contains("omp"), "{scope:?}");
        assert!(!scope.agent_on.contains("omp"), "{scope:?}");
    }
    release.send(()).unwrap();
    settle(&shared);
}

/// Reinstall on a pass that was refused, for a device that is not connected,
/// tries the device again by the one retry its row's Retry and `hide device
/// retry` run, and the pass waits for that connection: before, only the
/// helper was started in the background, the device stayed not connected
/// and the old refusal stayed on its row, which now leaves with the new
/// attempt.
#[test]
fn reinstall_after_a_refused_pass_on_a_device_not_connected_retries_the_device() {
    let shared = with_consent(None);
    shared.lock().unwrap().ingest_kit_report(
        DEVICE,
        &KitReport::refused(hide_kit::KitRefusal {
            cause: hide_kit::RefusalCause::Busy,
            path: None,
            variable: None,
            stop: None,
            detail: "another Hide was still changing this account's kit".into(),
        }),
    );
    assert!(shared.lock().unwrap().kit_view(DEVICE).refused.is_some());
    dispatch(
        &shared,
        "kit_reinstall",
        serde_json::json!({ "device_id": DEVICE }),
    );
    let runtime = shared.lock().unwrap();
    assert_eq!(diagnostic_count(&runtime, "device.retry"), 1);
    assert!(
        runtime.device_kit_pending.contains_key(DEVICE),
        "the pass runs once the device connects"
    );
    assert!(
        runtime.kit_view(DEVICE).refused.is_none(),
        "the old refusal leaves the row with the new attempt"
    );
}

/// A first pass that could not run (the retirement preflight refused, the
/// account lock timed out) says nothing about the record, so it must not end
/// the choice: the next pass that runs is the one that decides.
#[test]
fn a_first_pass_that_did_not_run_does_not_decide_the_first_run_choice() {
    use crate::model::AgentOnboarding::Pending;
    let shared = with_consent(None);
    shared.lock().unwrap().ingest_kit_report(
        crate::node::TEST_NODE,
        &KitReport::refused(hide_kit::KitRefusal {
            cause: hide_kit::RefusalCause::Busy,
            path: None,
            variable: None,
            stop: None,
            detail: "another Hide was still changing this account's kit".into(),
        }),
    );
    assert_eq!(onboarding(&shared), None);

    shared
        .lock()
        .unwrap()
        .ingest_kit_report(crate::node::TEST_NODE, &held_report());
    assert_eq!(onboarding(&shared), Some(Pending));
}

/// An existing Mac is never asked, and a device added later gets what the Mac
/// has on today (Claude Code, Codex and agy by default), as it did before the
/// first-run choice existed.
#[test]
fn an_existing_macs_agents_become_the_saved_choice_a_later_device_receives() {
    use crate::model::AgentOnboarding::Done;
    use hide_kit::Availability::Available;
    let shared = with_consent(None);
    let mut existing = ran(report(&[(ComponentId::Cli, ComponentState::Installed)]));
    existing.agents = vec![
        agent_report("claude-code", Available, true, ComponentState::Installed),
        agent_report("codex", Available, true, ComponentState::Installed),
        agent_report("omp", Available, false, ComponentState::Off),
    ];
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(crate::node::TEST_NODE, &existing);
    assert_eq!(onboarding(&shared), Some(Done));
    assert_eq!(
        shared
            .lock()
            .unwrap()
            .snapshot
            .ui_state
            .agent_onboarding_agents,
        ["claude-code", "codex"]
    );

    shared
        .lock()
        .unwrap()
        .ingest_kit_report(DEVICE, &held_report());
    let runtime = shared.lock().unwrap();
    let Some(KitJob::Apply(scope)) = runtime.device_kit_pending.get(DEVICE) else {
        panic!("the device is given the Mac's agents");
    };
    assert_eq!(
        scope
            .agent_on
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["claude-code", "codex"]
    );
}

fn with_daemon(on: bool) -> KitReport {
    let mut answer = report(&[(ComponentId::Cli, ComponentState::Installed)]);
    answer.codex_daemon = Some(true);
    answer.codex_daemon_on = Some(on);
    answer
}

/// B27: Turn off Codex's shared server on a device rides one `reinstall`
/// call to its helper, is pending until that call answers, and the answer
/// is what the pane's popover shows; a second request while it runs is the
/// same intent and a machine already off has nothing to turn off.
#[test]
fn turning_a_devices_codex_shared_server_off_is_one_helper_call_with_its_own_answer() {
    let helper = KitDevice::answering(Ok(with_daemon(true)));
    let shared = with_consent(Some(Arc::clone(&helper)));
    shared
        .lock()
        .unwrap()
        .queue_device_kit(DEVICE, KitJob::Status);
    settle(&shared);
    assert_eq!(kit(&shared).codex_daemon_on, Some(true));

    let mut done = with_daemon(false);
    done.codex_daemon_off = Some(hide_kit::CodexDaemonOff::Done { no_daemon: None });
    *helper.answer.lock().unwrap() = Ok(done);
    dispatch(
        &shared,
        "codex_daemon_disable",
        serde_json::json!({ "device_id": DEVICE }),
    );
    assert_eq!(
        kit(&shared).codex_daemon_off,
        Some(crate::model::CodexDaemonOffSnapshot::Pending)
    );
    settle(&shared);

    let calls = helper.calls();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(
        calls[1].0,
        KitAction::Reinstall {
            components: Vec::new(),
            agents_on: Vec::new(),
            agents_off: Vec::new(),
            codex_daemon_off: true,
        }
    );
    let after = kit(&shared);
    assert_eq!(
        after.codex_daemon_off,
        Some(crate::model::CodexDaemonOffSnapshot::Done)
    );
    assert_eq!(after.codex_daemon_on, Some(false));

    // Already off: nothing to turn off, so no second call.
    dispatch(
        &shared,
        "codex_daemon_disable",
        serde_json::json!({ "device_id": DEVICE }),
    );
    settle(&shared);
    assert_eq!(helper.calls().len(), 2);
}

#[test]
fn a_refused_or_unanswered_request_ends_as_a_code_and_a_later_read_does_not_erase_it() {
    let helper = KitDevice::answering(Ok(with_daemon(true)));
    let shared = with_consent(Some(Arc::clone(&helper)));
    shared
        .lock()
        .unwrap()
        .queue_device_kit(DEVICE, KitJob::Status);
    settle(&shared);

    let mut refused = with_daemon(true);
    refused.codex_daemon_off = Some(hide_kit::CodexDaemonOff::Failed {
        reason: hide_kit::CodexDaemonOffFailure::CodexRefused,
        detail: "config.toml is locked".to_owned(),
    });
    *helper.answer.lock().unwrap() = Ok(refused);
    dispatch(
        &shared,
        "codex_daemon_disable",
        serde_json::json!({ "device_id": DEVICE }),
    );
    settle(&shared);
    let failed = crate::model::CodexDaemonOffSnapshot::Failed {
        reason: hide_kit::CodexDaemonOffFailure::CodexRefused,
    };
    assert_eq!(kit(&shared).codex_daemon_off, Some(failed));
    assert_eq!(kit(&shared).codex_daemon_on, Some(true), "left as it was");

    // A plain read says nothing about the request, so it keeps the answer.
    *helper.answer.lock().unwrap() = Ok(with_daemon(true));
    shared
        .lock()
        .unwrap()
        .queue_device_kit(DEVICE, KitJob::Status);
    settle(&shared);
    assert_eq!(kit(&shared).codex_daemon_off, Some(failed));

    // A call that never ran to a report is the machine not being reachable.
    *helper.answer.lock().unwrap() = Err("the helper went away".to_owned());
    dispatch(
        &shared,
        "codex_daemon_disable",
        serde_json::json!({ "device_id": DEVICE }),
    );
    settle(&shared);
    assert_eq!(
        kit(&shared).codex_daemon_off,
        Some(crate::model::CodexDaemonOffSnapshot::Failed {
            reason: hide_kit::CodexDaemonOffFailure::Unreachable
        })
    );
}

/// Waits until the device helper has received `count` kit calls.
#[allow(clippy::disallowed_methods)] // a polling helper: it sleeps between observations of a state, bounded by a deadline
fn wait_for_calls(helper: &KitDevice, count: usize) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while helper.calls().len() < count {
        assert!(Instant::now() < deadline, "the helper never got the call");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// This machine's row: the kit of the core's own node, read from the
/// snapshot as the screen reads it.
fn own_kit(shared: &Mutex<Runtime>) -> crate::model::KitSnapshot {
    let runtime = shared.lock().unwrap();
    let node = runtime.node.clone();
    runtime
        .snapshot()
        .navigator
        .devices
        .iter()
        .find(|device| device.id == node.as_str())
        .expect("this machine's row")
        .kit
        .clone()
}

/// Waits until this machine's kit is no longer busy.
#[allow(clippy::disallowed_methods)] // a polling helper: it sleeps between observations of a state, bounded by a deadline
fn settle_own(shared: &Mutex<Runtime>) -> crate::model::KitSnapshot {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let kit = own_kit(shared);
        if !kit.busy {
            return kit;
        }
        assert!(
            Instant::now() < deadline,
            "this machine's kit worker never finished"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A device's kit read with its Codex shared server on and, when given, the
/// answer to a turn-off.
fn shared_server(running: bool, off: Option<hide_kit::CodexDaemonOff>) -> KitReport {
    KitReport {
        codex_daemon: Some(true),
        codex_daemon_on: Some(!matches!(off, Some(hide_kit::CodexDaemonOff::Done { .. }))),
        codex_daemon_running: Some(running),
        codex_daemon_off: off,
        ..KitReport::default()
    }
}

/// How many of the helper's calls carried the shared-server turn-off.
fn turn_offs(helper: &KitDevice) -> usize {
    helper
        .calls()
        .iter()
        .filter(|call| {
            matches!(
                call.0,
                KitAction::Reinstall {
                    codex_daemon_off: true,
                    ..
                }
            )
        })
        .count()
}

fn records_of(records: &[serde_json::Value], kind: &str) -> usize {
    records
        .iter()
        .filter(|record| record["kind"] == kind)
        .count()
}

/// PRD codex-daemon-apply B11: the confirmation named what disconnects now,
/// so a device takes the turn-off, which stops its running daemon, only over
/// the helper connection it was confirmed on; a request while the helper is
/// away is refused into the log and changes nothing.
#[test]
fn a_turn_off_for_a_device_whose_helper_is_away_is_refused_into_the_log() {
    let shared = with_consent(None);
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(DEVICE, &shared_server(true, None));
    assert!(kit(&shared).shares_codex_server());

    let ((), records) = crate::diagnostics::capture(|| {
        assert!(!dispatch(
            &shared,
            "codex_daemon_disable",
            serde_json::json!({ "device_id": DEVICE }),
        ));
    });
    assert_eq!(
        records_of(&records, "codex_daemon_off.refused"),
        1,
        "{records:?}"
    );
    assert_eq!(kit(&shared).codex_daemon_off, None);
    assert!(
        shared
            .lock()
            .unwrap()
            .snapshot()
            .status
            .last_error
            .is_none()
    );
    assert!(
        !shared
            .lock()
            .unwrap()
            .device_kit_pending
            .contains_key(DEVICE)
    );
}

/// B11: a connection that ends before the worker takes the turn-off drops
/// it: the request ends as unreachable, the log says so, and the next
/// connection never runs a stop nobody confirmed against it.
#[test]
fn a_turn_off_confirmed_on_one_connection_never_runs_on_the_next() {
    use crate::model::CodexDaemonOffSnapshot as Off;
    let (helper, release) = KitDevice::held(Ok(shared_server(true, None)));
    let shared = with_consent(Some(Arc::clone(&helper)));
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(DEVICE, &shared_server(true, None));
    shared
        .lock()
        .unwrap()
        .queue_device_kit(DEVICE, KitJob::Status);
    // The turn-off waits in the queue behind the call the helper holds.
    wait_for_calls(&helper, 1);
    let ((), records) = crate::diagnostics::capture(|| {
        assert!(dispatch(
            &shared,
            "codex_daemon_disable",
            serde_json::json!({ "device_id": DEVICE }),
        ));
    });
    assert_eq!(records_of(&records, "codex_daemon_off.requested"), 1);
    assert_eq!(kit(&shared).codex_daemon_off, Some(Off::Pending));

    let ((), records) = crate::diagnostics::capture(|| {
        let mut runtime = shared.lock().unwrap();
        let generation = runtime.device_host_generation(DEVICE);
        runtime.ingest_host_closed(DEVICE, generation, "connection lost".to_owned());
    });
    assert_eq!(
        records_of(&records, "codex_daemon_off.dropped"),
        1,
        "{records:?}"
    );
    assert_eq!(
        kit(&shared).codex_daemon_off,
        Some(Off::Failed {
            reason: hide_kit::CodexDaemonOffFailure::Unreachable
        })
    );
    assert!(!matches!(
        shared.lock().unwrap().device_kit_pending.get(DEVICE),
        Some(KitJob::Apply(scope)) if scope.codex_daemon_off
    ));
    release.send(()).unwrap();
    settle(&shared);
    assert_eq!(turn_offs(&helper), 0, "the stop never reached the helper");
}

/// B11: a device's turn-off is its own helper call, carrying the request;
/// only the answer for the run still current settles it, so a late answer
/// from a run that already settled changes nothing.
#[test]
fn a_late_answer_for_a_turn_off_run_that_settled_changes_nothing() {
    use crate::model::CodexDaemonOffSnapshot as Off;
    let helper = KitDevice::answering(Ok(shared_server(
        false,
        Some(hide_kit::CodexDaemonOff::Done { no_daemon: None }),
    )));
    let shared = with_consent(Some(Arc::clone(&helper)));
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(DEVICE, &shared_server(true, None));
    assert!(dispatch(
        &shared,
        "codex_daemon_disable",
        serde_json::json!({ "device_id": DEVICE }),
    ));
    settle(&shared);
    assert_eq!(turn_offs(&helper), 1);
    assert_eq!(kit(&shared).codex_daemon_off, Some(Off::Done));
    let run = shared.lock().unwrap().codex_daemon_off_runs;
    assert!(shared.lock().unwrap().codex_daemon_off_running.is_empty());

    // The same run answering again, late, as a failure or a report.
    shared.lock().unwrap().ingest_device_kit_answer(
        DEVICE,
        crate::runtime::DeviceKitAnswer::Report(Err("connection lost".to_owned())),
        Some(run),
    );
    shared.lock().unwrap().ingest_device_kit_answer(
        DEVICE,
        crate::runtime::DeviceKitAnswer::Report(Ok(shared_server(
            true,
            Some(hide_kit::CodexDaemonOff::Failed {
                reason: hide_kit::CodexDaemonOffFailure::StopFailed,
                detail: "late".to_owned(),
            }),
        ))),
        Some(run),
    );
    assert_eq!(kit(&shared).codex_daemon_off, Some(Off::Done));
}

/// PRD core-host-node D-21: this machine's kit runs on the core's own node,
/// asked with the command folder in its home, and its row shows what the
/// node answered.
#[test]
fn this_machines_kit_runs_on_its_own_node() {
    let shared = device_runtime(None, None);
    let node = KitDevice::answering(Ok(report(&[(ComponentId::Cli, ComponentState::Installed)])));
    shared.lock().unwrap().queue_local_kit_launch();
    let pump = crate::kit::KitPump::spawn(
        shared.weak(),
        crate::handle::ChangeNotifier::noop(),
        Arc::clone(&node) as Arc<dyn NodeLink>,
        shared.lock().unwrap().node.clone(),
    )
    .unwrap();

    let kit = settle_own(&shared);
    drop(pump);
    assert_eq!(
        node.calls(),
        vec![(KitAction::Apply, "~/.local/bin".to_owned())]
    );
    assert_eq!(kit.unavailable, None);
    assert!(
        kit.components
            .iter()
            .any(|part| part.id == ComponentId::Cli && part.state == ComponentState::Installed),
        "{kit:?}"
    );
}

/// The node protocol is held until the test supplies each reply. No host
/// filesystem, provider or operator hook is reached by these lifecycle tests.
type HeldKitCall = (
    Call,
    std::sync::mpsc::Sender<Result<serde_json::Value, String>>,
);

struct HeldKitHost(std::sync::mpsc::Sender<HeldKitCall>);

impl NodeLink for HeldKitHost {
    fn call(&self, call: Call, timeout: Duration) -> Result<LinkAnswer, LinkError> {
        let (reply, answer) = std::sync::mpsc::channel();
        self.0
            .send((call, reply))
            .map_err(|_| LinkError::NotConnected("fixture ended".into()))?;
        answer
            .recv_timeout(timeout.min(Duration::from_secs(10)))
            .map_err(|error| LinkError::Unknown(error.to_string()))?
            .map(LinkAnswer::Parsed)
            .map_err(LinkError::Unknown)
    }
}

fn diagnosis_status(status: hide_agent_hooks::HookStatus) -> hide_agent_hooks::Diagnosis {
    super::agent_connection::diagnosis(status, hide_agent_hooks::HookStatus::NotInstalled)
}

#[test]
fn local_hook_diagnosis_and_merged_installs_have_one_ordered_owner() {
    let shared = device_runtime(None, None);
    let (requests, calls) = std::sync::mpsc::channel();
    let pump = crate::kit::KitPump::spawn(
        shared.weak(),
        crate::handle::ChangeNotifier::noop(),
        Arc::new(HeldKitHost(requests)),
        shared.lock().unwrap().node.clone(),
    )
    .unwrap();
    let (call, reply) = calls.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(matches!(call, Call::HookDiagnosis));
    for _ in 0..50 {
        shared.lock().unwrap().queue_local_kit_launch();
    }
    let before = diagnosis_status(hide_agent_hooks::HookStatus::NotInstalled);
    reply
        .send(Ok(serde_json::to_value(before).unwrap()))
        .unwrap();
    let (call, reply) = calls.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(matches!(
        call,
        Call::Kit {
            action: KitAction::Apply,
            ..
        }
    ));
    reply
        .send(Ok(serde_json::to_value(report(&[])).unwrap()))
        .unwrap();
    // The pass may have settled a profile's removal, so the list is read.
    let (call, reply) = calls.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(
        matches!(call, Call::ProfileList { values: false }),
        "{call:?}"
    );
    reply.send(Ok(serde_json::json!({"version": 0}))).unwrap();
    let (call, reply) = calls.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(matches!(call, Call::HookDiagnosis));
    let after = diagnosis_status(hide_agent_hooks::HookStatus::Off);
    reply
        .send(Ok(serde_json::to_value(&after).unwrap()))
        .unwrap();
    wait(&shared, "post-install hook diagnosis", |runtime| {
        runtime.hook_diagnosis.as_ref() == Some(&after)
    });
    drop(pump);
    assert!(
        calls.try_recv().is_err(),
        "no duplicate install remains, and the next read is a minute away"
    );
    assert_eq!(shared.lock().unwrap().hook_diagnosis.as_ref(), Some(&after));
}

/// with-hide/hide#3484: Codex's `--version` answered too late at launch, and
/// this machine's version stayed unknown until a window showed Settings, so
/// no composer of its was checked and a letter held on a possible draft was
/// never released. The read is made again with no window, and the version it
/// then finds is the one the doorbell reads composers by.
#[test]
fn a_version_the_launch_read_missed_is_read_again_without_a_window() {
    let shared = device_runtime(None, None);
    let (requests, calls) = std::sync::mpsc::channel();
    let pump = crate::kit::KitPump::spawn_refreshing(
        shared.weak(),
        crate::handle::ChangeNotifier::noop(),
        Arc::new(HeldKitHost(requests)),
        shared.lock().unwrap().node.clone(),
        Duration::from_millis(1),
    )
    .unwrap();
    let known = super::agent_connection::diagnosis(
        super::agent_connection::installed(),
        super::agent_connection::installed(),
    );
    let mut missed = known.clone();
    missed.runtimes[1].memory_compatibility =
        hide_agent_hooks::MemoryCompatibility::UpdateRequired {
            installed_version: None,
            minimum_version: "0.1.0".to_owned(),
        };
    for answer in [&missed, &known] {
        let (call, reply) = calls.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(matches!(call, Call::HookDiagnosis));
        reply
            .send(Ok(serde_json::to_value(answer).unwrap()))
            .unwrap();
        wait(&shared, "the hook diagnosis", |runtime| {
            runtime.hook_diagnosis.as_ref() == Some(answer)
        });
        assert!(!shared.lock().unwrap().settings_observed());
    }
    drop(calls);
    drop(pump);
}

/// The same miss is in the log, named by machine and agent, once for as long
/// as it lasts: a held letter's cause was found only by elimination before.
#[test]
fn a_hooked_agent_whose_version_was_not_read_is_logged_until_it_is() {
    let mut runtime = runtime();
    let known = super::agent_connection::diagnosis(
        super::agent_connection::installed(),
        super::agent_connection::installed(),
    );
    let mut missed = known.clone();
    missed.runtimes[1].memory_compatibility =
        hide_agent_hooks::MemoryCompatibility::UpdateRequired {
            installed_version: None,
            minimum_version: "0.1.0".to_owned(),
        };
    let node = runtime.node.clone();
    let mut logged = |diagnosis: &hide_agent_hooks::Diagnosis| {
        let (_, records) = crate::diagnostics::capture(|| {
            runtime.ingest_hook_diagnosis(diagnosis.clone());
        });
        records
            .into_iter()
            .filter(|record| record["kind"] == "version.unread")
            .map(|record| (record["node"].clone(), record["agent"].clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        logged(&missed),
        [(serde_json::json!(node.as_str()), serde_json::json!("codex"))]
    );
    assert_eq!(logged(&missed), [], "once for one answer");
    assert_eq!(logged(&known), []);
}

#[test]
fn stopping_local_kit_joins_the_held_diagnosis_without_publishing_or_starting_pending_work() {
    let shared = device_runtime(None, None);
    let (requests, calls) = std::sync::mpsc::channel();
    let pump = crate::kit::KitPump::spawn(
        shared.weak(),
        crate::handle::ChangeNotifier::noop(),
        Arc::new(HeldKitHost(requests)),
        shared.lock().unwrap().node.clone(),
    )
    .unwrap();
    let (call, reply) = calls.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(matches!(call, Call::HookDiagnosis));
    shared.lock().unwrap().queue_local_kit_launch();
    pump.stop();
    let dropping = std::thread::spawn(move || drop(pump));
    // Shutdown must not hold Runtime while the host is still answering.
    assert!(shared.try_lock().is_ok());
    reply
        .send(Ok(serde_json::to_value(diagnosis_status(
            hide_agent_hooks::HookStatus::Off,
        ))
        .unwrap()))
        .unwrap();
    dropping.join().unwrap();
    assert!(
        shared.lock().unwrap().hook_diagnosis.is_none(),
        "a retiring owner's reply is stale"
    );
    assert!(
        calls.try_recv().is_err(),
        "stopping cancels the pending install"
    );
}

/// PRD codex-daemon-apply B11 on this machine: the turn-off needs no helper
/// connection here and goes to the core's own node as the kit's reinstall
/// with `codex_daemon_off`, whose answer settles this machine's row.
#[test]
fn this_machines_shared_server_turn_off_goes_to_its_own_node() {
    let shared = device_runtime(None, None);
    let own = shared.lock().unwrap().node.clone();
    shared
        .lock()
        .unwrap()
        .ingest_kit_report(own.as_str(), &shared_server(true, None));
    assert!(dispatch(
        &shared,
        "codex_daemon_disable",
        serde_json::json!({ "device_id": own.as_str() }),
    ));
    let node = KitDevice::answering(Ok(shared_server(
        false,
        Some(hide_kit::CodexDaemonOff::Done { no_daemon: None }),
    )));
    let pump = crate::kit::KitPump::spawn(
        shared.weak(),
        crate::handle::ChangeNotifier::noop(),
        Arc::clone(&node) as Arc<dyn NodeLink>,
        own.clone(),
    )
    .unwrap();

    let kit = settle_own(&shared);
    drop(pump);
    assert_eq!(turn_offs(&node), 1, "{:?}", node.calls());
    assert_eq!(
        kit.codex_daemon_off,
        Some(crate::model::CodexDaemonOffSnapshot::Done)
    );
}

/// B11: a node outside the desktop package installs nothing, and this
/// machine's row says why with the node's own reason.
#[test]
fn a_standalone_own_node_installs_nothing_and_says_why() {
    let shared = device_runtime(None, None);
    let home = tempfile::tempdir().unwrap();
    shared.lock().unwrap().queue_local_kit_launch();
    let pump = crate::kit::KitPump::spawn(
        shared.weak(),
        crate::handle::ChangeNotifier::noop(),
        Arc::new(hide_node::Local::new(Some(home.path().to_path_buf()))),
        shared.lock().unwrap().node.clone(),
    )
    .unwrap();

    let kit = settle_own(&shared);
    drop(pump);
    assert_eq!(
        kit.unavailable,
        Some(crate::model::KitUnavailable::Standalone)
    );
    assert_eq!(
        std::fs::read_dir(home.path()).unwrap().count(),
        0,
        "nothing is written into the node's home"
    );
}

/// Letter-720: a device link that was lost or could not start is tried
/// again on its own after two seconds, the wait doubling to a minute; a read
/// before then starts nothing, and the operator's Retry tries at once and
/// begins the schedule over.
#[test]
fn a_failed_device_link_is_tried_again_after_a_doubling_wait() {
    let probe = device_runtime(None, None);
    let shared = device_runtime(Some(granted(&probe)), None);
    // Held throughout, so an attempt's own answer never lands; each failure
    // is ingested here instead.
    let mut runtime = shared.lock().unwrap();
    runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
    let mut waits = Vec::new();
    for _ in 0..7 {
        let generation = runtime.device_host_generation(DEVICE);
        let before = super::unix_milliseconds();
        runtime.ingest_host_established(
            DEVICE,
            generation,
            Err(hide_node_link::device::EstablishError::Helper(
                "the device did not answer".to_owned(),
            )),
        );
        let at = runtime.device_host_retries[DEVICE].at_unix_ms.unwrap();
        waits.push((at - before) / 1_000);
        // A read before the wait is over starts nothing.
        assert!(runtime.node_link(DEVICE).is_err());
        assert_eq!(runtime.device_host_generation(DEVICE), generation);
        assert!(!runtime.tick_device_hosts(at - 1));
        assert_eq!(runtime.device_host_generation(DEVICE), generation);
        runtime.tick_device_hosts(at);
        assert_eq!(runtime.device_host_generation(DEVICE), generation + 1);
    }
    assert_eq!(waits, [2, 4, 8, 16, 32, 60, 60]);

    let generation = runtime.device_host_generation(DEVICE);
    runtime.ingest_host_established(
        DEVICE,
        generation,
        Err(hide_node_link::device::EstablishError::Helper(
            "again".to_owned(),
        )),
    );
    runtime.retry_device_host_now(DEVICE, hosts::HostAttempt::Operator);
    assert_eq!(runtime.device_host_generation(DEVICE), generation + 1);
    let generation = runtime.device_host_generation(DEVICE);
    let before = super::unix_milliseconds();
    runtime.ingest_host_established(
        DEVICE,
        generation,
        Err(hide_node_link::device::EstablishError::Helper(
            "again".to_owned(),
        )),
    );
    let at = runtime.device_host_retries[DEVICE].at_unix_ms.unwrap();
    assert_eq!((at - before) / 1_000, 2);
}

/// PRD core-host-node-terminal D-18, D-19, B17: a device's terminals ride its
/// node link. A device without consent opens no link, so none are installed
/// and its panes have no terminal; a link installs them, and its end removes
/// them and leaves the device's panes unavailable until a link is back.
#[test]
fn a_devices_terminals_ride_its_link_and_end_with_it() {
    let shared = device_runtime(None, None);
    {
        let mut runtime = shared.lock().unwrap();
        let terminals = record_terminals(&mut runtime);
        runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
        assert!(matches!(
            runtime.device_hosts[DEVICE].phase,
            hosts::HostPhase::NotAllowed
        ));
        assert!(terminals.devices().is_empty());
    }

    let probe = device_runtime(None, None);
    let shared = device_runtime(Some(granted(&probe)), None);
    let mut runtime = shared.lock().unwrap();
    let terminals = record_terminals(&mut runtime);
    runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
    let generation = runtime.device_host_generation(DEVICE);
    let established = established_with_terminals();
    runtime.ingest_host_established(
        DEVICE,
        generation,
        Ok(hosts::HostReady::Dialed(Box::new(established))),
    );
    assert_eq!(terminals.devices(), ["install:studio"]);

    let pane = "remote:studio:pane:w1:p1";
    runtime.ensure_terminal_pane(pane);
    report_terminal(&mut runtime, pane, terminal_state("controlling", 1));
    runtime.ingest_host_closed(DEVICE, generation, "the link dropped".to_owned());
    assert_eq!(terminals.devices(), ["install:studio", "remove:studio"]);
    let projected = runtime
        .snapshot()
        .terminal
        .panes
        .iter()
        .find(|row| row.pane_id == pane)
        .expect("the device's pane stays projected")
        .clone();
    assert_eq!(projected.transport_state, "unavailable");
    assert_eq!(
        projected.transport_exit_category.as_deref(),
        Some("device_unavailable")
    );
}

/// PRD wsl-device B16: where a WSL device shows its PC's drives is the
/// helper's own report, carried on the device's host row while its link
/// lives; a device that reports none has none.
#[test]
fn a_devices_windows_drives_are_what_its_helper_reports() {
    let probe = device_runtime(None, None);
    for reported in [Some("/mnt"), None] {
        let shared = device_runtime(Some(granted(&probe)), None);
        let mut runtime = shared.lock().unwrap();
        runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
        let generation = runtime.device_host_generation(DEVICE);
        let mut connected = established_with_terminals();
        connected.node.hello.windows_drives = reported.map(str::to_owned);
        runtime.ingest_host_established(
            DEVICE,
            generation,
            Ok(hosts::HostReady::Dialed(Box::new(connected))),
        );
        assert_eq!(
            runtime.host_snapshot(DEVICE).windows_drives.as_deref(),
            reported,
            "{reported:?}"
        );
    }
}

/// What a switch starts from names the program its device's node was
/// started from on the device's connection, whose `hide` every step of the
/// switch runs (with-hide/hide#3007), and none before the device connected.
#[test]
fn a_switch_starts_from_the_program_its_devices_connection_put_there() {
    let probe = device_runtime(None, None);
    let shared = device_runtime(Some(granted(&probe)), None);
    let mut runtime = shared.lock().unwrap();
    for registration in &mut runtime.snapshot.ui_state.device_registrations {
        if let crate::model::LinkOrigin::Dialed { naming, .. } = &mut registration.origin {
            *naming = crate::model::DeviceNaming::Named;
        }
    }
    let program = |runtime: &Runtime| {
        runtime
            .device_switch_source(DEVICE)
            .expect("a device to switch")
            .node_program
    };
    assert_eq!(program(&runtime), None);
    runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
    let generation = runtime.device_host_generation(DEVICE);
    let connected = established_with_terminals();
    let started = connected.helper_path.clone();
    runtime.ingest_host_established(
        DEVICE,
        generation,
        Ok(hosts::HostReady::Dialed(Box::new(connected))),
    );
    assert_eq!(program(&runtime), Some(started));
}

/// A device's connection whose node runs a terminal service.
fn established_with_terminals() -> hide_node_link::device::Established {
    established(
        KitDevice::answering(Err("not asked".to_owned())),
        Some(Arc::new(RecordedTerminals::default())),
    )
}

/// `DEVICE`'s connection over `host`, with `terminals` when its node runs a
/// terminal service.
pub(super) fn established(
    host: Arc<dyn crate::node_access::NodeLink>,
    terminals: Option<Arc<dyn hide_node_link::terminal::TerminalNode>>,
) -> hide_node_link::device::Established {
    established_on(DEVICE, host, terminals)
}

/// A connection over `host` to the machine whose id is `machine`, as its
/// probe and its node both read it: the device registered as `machine`.
pub(super) fn established_on(
    machine: &str,
    host: Arc<dyn crate::node_access::NodeLink>,
    terminals: Option<Arc<dyn hide_node_link::terminal::TerminalNode>>,
) -> hide_node_link::device::Established {
    let mut node = node_ready(host, terminals);
    node.hello.machine_identity = hide_node_link::protocol::MachineIdentity::Available {
        id: machine.to_owned(),
    };
    hide_node_link::device::Established {
        node,
        identity: hide_node_link::device::HostIdentity {
            user: "me".to_owned(),
            hostname: "studio.local".to_owned(),
            port: 22,
            machine_id: Some(machine.to_owned()),
            host_key_sha256: "key".to_owned(),
        },
        installed: false,
        helper_path: "/home/me/.local/share/hide/host-helper/0123456789abcdef/hided".to_owned(),
        upload: Default::default(),
        kit: None,
    }
}

/// A device's node answering over `host`, with `terminals` when it runs a
/// terminal service.
pub(super) fn node_ready(
    host: Arc<dyn crate::node_access::NodeLink>,
    terminals: Option<Arc<dyn hide_node_link::terminal::TerminalNode>>,
) -> hide_node_link::device::NodeReady {
    hide_node_link::device::NodeReady {
        host,
        hello: hide_node_link::protocol::Hello {
            protocol: hide_node_link::protocol::PROTOCOL_VERSION,
            version: "test".to_owned(),
            os: "macos".to_owned(),
            arch: "aarch64".to_owned(),
            home: None,
            home_real: None,
            machine_identity: hide_node_link::protocol::MachineIdentity::Unavailable {
                reason: "test".to_owned(),
            },
            reader_features: None,
            windows_drives: None,
        },
        terminals: terminals.ok_or_else(|| "the test's node runs no terminal service".to_owned()),
    }
}

const PANE: &str = "remote:studio:pane:w1:p1";

/// The device's engine session showing one pane in front, as its session sync
/// would publish it.
pub(super) fn session_with_pane() -> RemoteSessionSnapshot {
    let pane_id = PANE;
    let workspace_id = "remote:studio:workspace:w1";
    let checkout_id = "remote:studio:checkout:w1";
    let tab_id = "remote:studio:tab:w1:t1";
    let mut device_checkout = checkout(
        workspace_id,
        checkout_id,
        "/tmp/hide-studio-shown",
        Some(pane(pane_id, "/tmp/hide-studio-shown")),
    );
    device_checkout.tabs[0].id = Some(tab_id.to_owned());
    let mut device_workspace = workspace(
        workspace_id,
        "Studio",
        "/tmp/hide-studio-shown",
        vec![device_checkout],
    );
    device_workspace.remote_target_id = Some(DEVICE.to_owned());
    device_workspace.device_id = DEVICE.to_owned();
    RemoteSessionSnapshot {
        workspaces: vec![device_workspace],
        agents: Vec::new(),
        active_tab_ids: [(checkout_id.to_owned(), tab_id.to_owned())]
            .into_iter()
            .collect(),
        focused_workspace_id: Some(workspace_id.to_owned()),
        focused_checkout_id: Some(checkout_id.to_owned()),
        focused_tab_id: Some(tab_id.to_owned()),
        focused_pane_id: Some(pane_id.to_owned()),
        pane_layouts: Vec::new(),
        pane_hook_tokens: Default::default(),
        issue_tokens: Default::default(),
        issue_links: Default::default(),
    }
}

/// D-19, B17: the device's pane on screen attaches again inside the link
/// that comes back after one dropped, and its keys go nowhere meanwhile.
#[test]
fn a_devices_shown_pane_attaches_again_when_its_link_returns() {
    let probe = device_runtime(None, None);
    let shared = device_runtime(Some(granted(&probe)), None);
    let mut runtime = shared.lock().unwrap();
    let terminals = record_terminals(&mut runtime);
    let pane_id = PANE;
    let session = session_with_pane();
    runtime.set_front_device(Some(DEVICE.to_owned()));
    let attaches = |terminals: &RecordedTerminals| {
        terminals
            .take()
            .into_iter()
            .filter(|control| {
                matches!(control, TerminalControl::Attach { pane, .. } if pane == pane_id)
            })
            .count()
    };

    runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
    let first = runtime.device_host_generation(DEVICE);
    runtime.ingest_host_established(
        DEVICE,
        first,
        Ok(hosts::HostReady::Dialed(Box::new(
            established_with_terminals(),
        ))),
    );
    runtime.ingest_remote_session(DEVICE, Ok(session));
    assert_eq!(attaches(&terminals), 1, "the shown pane attached");
    report_terminal(&mut runtime, pane_id, terminal_state("controlling", 1));

    runtime.ingest_host_closed(DEVICE, first, "the link dropped".to_owned());
    assert_eq!(attaches(&terminals), 0, "nothing attaches without a link");
    assert_eq!(
        terminals.devices(),
        ["install:studio", "remove:studio"],
        "the dropped link took its terminals with it"
    );

    runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
    let second = runtime.device_host_generation(DEVICE);
    assert_ne!(first, second);
    runtime.ingest_host_established(
        DEVICE,
        second,
        Ok(hosts::HostReady::Dialed(Box::new(
            established_with_terminals(),
        ))),
    );
    assert_eq!(
        terminals.devices(),
        ["install:studio", "remove:studio", "install:studio"]
    );
    assert_eq!(attaches(&terminals), 1, "the shown pane attached again");
}

/// A pass that installed the CLI.
fn installed() -> KitReport {
    report(&[(ComponentId::Cli, ComponentState::Installed)])
}

pub(super) fn live_session() -> RemoteSessionSnapshot {
    RemoteSessionSnapshot {
        workspaces: Vec::new(),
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
    }
}

fn status_of(runtime: &Runtime) -> crate::model::RemoteStatusSnapshot {
    runtime
        .snapshot
        .status
        .remote
        .iter()
        .find(|status| status.target_id == DEVICE)
        .cloned()
        .expect("the device's remote status")
}

fn helper_failed() -> Result<hosts::HostReady, hide_node_link::device::EstablishError> {
    Err(hide_node_link::device::EstablishError::Helper(
        "the device did not answer".to_owned(),
    ))
}

/// A device's engine session that answers again means the machine can be
/// reached, so the helper link's retry is due now instead of at the end of a
/// wait grown while the machine was away; the wait after it keeps doubling,
/// and a session that flaps while the helper keeps failing moves the retry
/// forward once per outage, never once per flap.
#[test]
fn a_device_session_that_answers_again_makes_the_helper_retry_due_once_per_outage() {
    let probe = device_runtime(None, None);
    let shared = device_runtime(Some(granted(&probe)), None);
    let mut runtime = shared.lock().unwrap();
    runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
    for _ in 0..4 {
        let generation = runtime.device_host_generation(DEVICE);
        runtime.ingest_host_established(DEVICE, generation, helper_failed());
        let at = runtime.device_host_retries[DEVICE].at_unix_ms.unwrap();
        runtime.tick_device_hosts(at);
    }
    let generation = runtime.device_host_generation(DEVICE);
    runtime.ingest_host_established(DEVICE, generation, helper_failed());
    assert!(
        runtime.device_host_retries[DEVICE].at_unix_ms.unwrap()
            > super::unix_milliseconds() + 10_000,
        "the wait has grown past ten seconds"
    );

    let flap = |runtime: &mut Runtime| {
        runtime.ingest_remote_session(
            DEVICE,
            Err(SessionFetchError::Unreachable("no answer".to_owned())),
        );
        runtime.ingest_remote_session(DEVICE, Ok(live_session()));
    };
    flap(&mut runtime);
    let attempt = runtime.device_host_generation(DEVICE);
    assert_ne!(
        attempt, generation,
        "the machine answers again, so the helper link is tried at once"
    );

    // That attempt fails too; the wait after it is the schedule's next, not
    // the first one again.
    let before = super::unix_milliseconds();
    runtime.ingest_host_established(DEVICE, attempt, helper_failed());
    let at = runtime.device_host_retries[DEVICE].at_unix_ms.unwrap();
    assert_eq!(
        (at - before) / 1_000,
        60,
        "the doubling goes on to its cap, not back to two seconds"
    );

    for _ in 0..5 {
        flap(&mut runtime);
    }
    assert_eq!(
        runtime.device_host_generation(DEVICE),
        attempt,
        "five more flaps start no attempt"
    );
    assert_eq!(runtime.device_host_retries[DEVICE].at_unix_ms, Some(at));
}

/// A pane of a device whose helper link will be tried again by itself reads
/// reconnecting, not unavailable; one that waits for the operator still reads
/// unavailable, and so does one whose link is up without terminals.
#[test]
fn a_device_pane_waiting_for_its_helper_reads_reconnecting_only_while_it_will_retry() {
    let probe = device_runtime(None, None);
    let shared = device_runtime(Some(granted(&probe)), None);
    let mut runtime = shared.lock().unwrap();
    let _terminals = record_terminals(&mut runtime);
    runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
    let first = runtime.device_host_generation(DEVICE);
    runtime.ingest_host_established(
        DEVICE,
        first,
        Ok(hosts::HostReady::Dialed(Box::new(
            established_with_terminals(),
        ))),
    );
    runtime.ingest_remote_session(DEVICE, Ok(session_with_pane()));
    runtime.set_front_device(Some(DEVICE.to_owned()));
    report_terminal(&mut runtime, PANE, terminal_state("controlling", 1));
    let notice = |runtime: &Runtime| {
        runtime.snapshot.terminal.headers[PANE]
            .notice
            .as_ref()
            .map(|notice| notice.kind.clone())
    };
    assert_eq!(notice(&runtime), None);

    runtime.ingest_host_closed(DEVICE, first, "the link dropped".to_owned());
    assert_eq!(notice(&runtime).as_deref(), Some("reconnecting"));

    // The retry finds no SSH connection to dial and schedules no other: the
    // pane waits for something that is not coming, so it is not reconnecting.
    let at = runtime.device_host_retries[DEVICE].at_unix_ms.unwrap();
    runtime.tick_device_hosts(at);
    assert_eq!(notice(&runtime).as_deref(), Some("unavailable"));

    runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
    let second = runtime.device_host_generation(DEVICE);
    runtime.ingest_host_established(
        DEVICE,
        second,
        Err(hide_node_link::device::EstablishError::unsupported(
            hide_node_link::device::UnsupportedCause::Platform,
            "this build cannot serve the device",
        )),
    );
    assert_eq!(
        notice(&runtime).as_deref(),
        Some("unavailable"),
        "a device waiting for the operator is not reconnecting"
    );
}

/// A Reconnect pressed while the device still does not answer is a new
/// attempt, not a new device: the last state it reported stays on screen, the
/// age says when it first stopped answering, and a queued Reinstall waits for
/// the link (UI_BEHAVIOR, the Overview's unreachable body).
#[test]
fn reconnecting_a_device_that_is_still_down_keeps_its_last_state_age_and_queued_work() {
    let probe = device_runtime(None, None);
    let shared = device_runtime(Some(granted(&probe)), None);
    let mut runtime = shared.lock().unwrap();
    runtime.ingest_remote_session(DEVICE, Ok(session_with_pane()));
    runtime.ingest_remote_session(
        DEVICE,
        Err(SessionFetchError::Unreachable("no answer".to_owned())),
    );
    let since = 1_000;
    runtime
        .snapshot
        .status
        .remote
        .iter_mut()
        .find(|status| status.target_id == DEVICE)
        .unwrap()
        .unreachable_since_unix_ms = Some(since);
    runtime.queue_kit_reinstall(DEVICE, vec![ComponentId::Cli]);
    assert!(runtime.device_kit_pending.contains_key(DEVICE));

    assert!(runtime.retry_remote_device(DEVICE));

    let status = status_of(&runtime);
    assert!(status.session.is_some(), "the last state stays on screen");
    assert_ne!(status.state, "connected");
    assert_eq!(status.unreachable_since_unix_ms, Some(since));
    assert!(
        runtime.device_kit_pending.contains_key(DEVICE),
        "a queued Reinstall is not dropped"
    );
}

/// A helper link that ended while its connection was still being set up has
/// no one to hear it end once the connection is stored, so it is read as a
/// lost link then: tried again on its own, never stored ready and dead.
#[test]
fn a_helper_link_that_closed_during_establish_is_retried_not_stored_ready() {
    let probe = device_runtime(None, None);
    let shared = device_runtime(Some(granted(&probe)), None);
    let mut runtime = shared.lock().unwrap();
    runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
    let generation = runtime.device_host_generation(DEVICE);
    let host = KitDevice::answering(Err("not asked".to_owned()));
    host.close("the link dropped during hello");
    // The close was heard while the attempt still ran, which ignores it.
    assert!(!runtime.ingest_host_closed(DEVICE, generation, "the link dropped".to_owned()));
    runtime.ingest_host_established(
        DEVICE,
        generation,
        Ok(hosts::HostReady::Dialed(Box::new(established(host, None)))),
    );
    assert!(
        matches!(
            runtime.device_hosts[DEVICE].phase,
            hosts::HostPhase::Unavailable(_)
        ),
        "a dead link is not stored ready"
    );
    assert!(
        runtime.device_host_retries[DEVICE].at_unix_ms.is_some(),
        "its retry is scheduled"
    );
}

/// The session answering again while a helper attempt still runs leaves that
/// attempt alone; should it fail, the retry is due at once, the once, and the
/// wait after that is the schedule's next.
#[test]
fn a_session_back_while_the_helper_link_starts_makes_its_failure_retry_at_once_once() {
    let probe = device_runtime(None, None);
    let shared = device_runtime(Some(granted(&probe)), None);
    let mut runtime = shared.lock().unwrap();
    runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
    for _ in 0..4 {
        let generation = runtime.device_host_generation(DEVICE);
        runtime.ingest_host_established(DEVICE, generation, helper_failed());
        let at = runtime.device_host_retries[DEVICE].at_unix_ms.unwrap();
        runtime.tick_device_hosts(at);
    }
    runtime.device_hosts.get_mut(DEVICE).unwrap().phase = hosts::HostPhase::Connecting;
    let generation = runtime.device_host_generation(DEVICE);

    runtime.ingest_remote_session(DEVICE, Ok(live_session()));
    assert_eq!(
        runtime.device_host_generation(DEVICE),
        generation,
        "the attempt that is running is left alone"
    );

    let before = super::unix_milliseconds();
    runtime.ingest_host_established(DEVICE, generation, helper_failed());
    let at = runtime.device_host_retries[DEVICE].at_unix_ms.unwrap();
    assert!(at - before < 1_000, "its failure is retried at once");
    runtime.tick_device_hosts(at);

    // The next attempt fails after another flap: no second shortcut.
    runtime.device_hosts.get_mut(DEVICE).unwrap().phase = hosts::HostPhase::Connecting;
    let generation = runtime.device_host_generation(DEVICE);
    runtime.ingest_remote_session(
        DEVICE,
        Err(SessionFetchError::Unreachable("no answer".to_owned())),
    );
    runtime.ingest_remote_session(DEVICE, Ok(live_session()));
    let before = super::unix_milliseconds();
    runtime.ingest_host_established(DEVICE, generation, helper_failed());
    let at = runtime.device_host_retries[DEVICE].at_unix_ms.unwrap();
    assert_eq!((at - before) / 1_000, 60);
}

/// Revoking the helper ends the device's terminals with its link: a pane the
/// operator could type into reads unavailable at once, naming consent as the
/// reason, instead of looking live while every key is dropped.
#[test]
fn revoking_the_helper_ends_the_devices_terminals_and_its_panes_say_why() {
    let probe = device_runtime(None, None);
    let shared = device_runtime(Some(granted(&probe)), None);
    let mut runtime = shared.lock().unwrap();
    let terminals = record_terminals(&mut runtime);
    runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
    let generation = runtime.device_host_generation(DEVICE);
    runtime.ingest_host_established(
        DEVICE,
        generation,
        Ok(hosts::HostReady::Dialed(Box::new(
            established_with_terminals(),
        ))),
    );
    runtime.ingest_remote_session(DEVICE, Ok(session_with_pane()));
    report_terminal(&mut runtime, PANE, terminal_state("controlling", 1));
    let notice = |runtime: &Runtime| {
        runtime.snapshot.terminal.headers[PANE]
            .notice
            .as_ref()
            .map(|notice| notice.kind.clone())
    };
    assert_eq!(notice(&runtime), None);

    runtime.set_host_consent(DEVICE, false);

    assert_eq!(terminals.devices(), ["install:studio", "remove:studio"]);
    let pane = runtime
        .snapshot()
        .terminal
        .panes
        .iter()
        .find(|row| row.pane_id == PANE)
        .expect("the pane stays projected")
        .clone();
    assert_eq!(pane.transport_state, "unavailable");
    assert_eq!(notice(&runtime).as_deref(), Some("helper_not_allowed"));

    runtime.set_host_consent(DEVICE, true);
    assert_ne!(
        notice(&runtime).as_deref(),
        Some("helper_not_allowed"),
        "allowing it again ends the consent wait"
    );
}

// Records the public analytics boundary, without a transport or a PostHog project.
#[derive(Debug, Default)]
struct DeviceStatistics(Mutex<Vec<crate::product_analytics::Event>>);

impl crate::product_analytics::Sink for DeviceStatistics {
    fn set_enabled(&self, _enabled: bool) {}
    fn capture(&self, event: crate::product_analytics::Event) {
        self.0.lock().unwrap().push(event);
    }
}

/// A completed bootstrap is one outcome, even when status reads, snapshots,
/// or another completion arrive. A reconnect that is ready again, as after
/// the device slept, is the same state and sends nothing.
#[test]
fn device_connect_statistics_count_a_ready_device_once_across_reconnects() {
    use crate::product_analytics::{DeviceOutcome, DevicePlatform, Event};
    let shared = with_consent(None);
    let statistics = Arc::new(DeviceStatistics::default());
    for _ in 0..2 {
        let helper = KitDevice::answering(Ok(installed()));
        let mut runtime = shared.lock().unwrap();
        runtime.product_analytics = Some(statistics.clone());
        runtime.close_device_host(DEVICE, "fixture reconnect");
        runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
        // The fixture supplies an already-established device instead of
        // dialing SSH. Admit the same attempt the outbound worker owns.
        runtime.begin_device_connect(DEVICE);
        let generation = runtime.device_host_generation(DEVICE);
        for _ in 0..2 {
            let mut connected = established(helper.clone(), None);
            connected.kit = Some(Ok(Box::new(installed())));
            runtime.ingest_host_established(
                DEVICE,
                generation,
                Ok(hosts::HostReady::Dialed(Box::new(connected))),
            );
        }
        runtime.refresh_device_snapshots();
        runtime.snapshot();
        runtime.queue_device_kit(DEVICE, KitJob::Status);
        drop(runtime);
        settle(&shared);
        // A link ending after ready is not a second final outcome of that dial.
        shared.lock().unwrap().ingest_host_closed(
            DEVICE,
            generation,
            "fixture link ended".to_owned(),
        );
    }
    assert_eq!(
        *statistics.0.lock().unwrap(),
        [Event::DeviceConnected {
            outcome: DeviceOutcome::Ready,
            platform: DevicePlatform::MacosAarch64,
            path: None,
        }]
    );
}

/// A paired machine's device says the path its connection came up on, once:
/// a ready over SSH sends `path` `ssh`, and a later move of that connection
/// sends nothing, since the outcome is the same.
#[test]
fn a_paired_machine_ready_over_ssh_sends_path_ssh_once() {
    use crate::peer_machines::{PeerMachine, PeerOpens, PeerPath};
    use crate::product_analytics::{DeviceOutcome, DevicePath, DevicePlatform, Event};
    let shared = with_consent(None);
    let statistics = Arc::new(DeviceStatistics::default());
    let key = "ab".repeat(32);
    let machine = |path| PeerMachine {
        key: key.clone(),
        device_id: DEVICE.to_owned(),
        name: "Studio".to_owned(),
        named: false,
        system: None,
        opens: Some(PeerOpens::Active),
        opened_by: None,
        connected: true,
        settings_copy: false,
        usage_days: false,
        agent_catalog: false,
        project_kind: false,
        bot_talk: false,
        bot_asks: false,
        path: Some(path),
        reason: None,
        update: None,
        hide: None,
        wsl: None,
        helper_device: None,
        ssh: None,
    };
    for path in [PeerPath::Ssh, PeerPath::Direct] {
        let helper = KitDevice::answering(Ok(installed()));
        let mut runtime = shared.lock().unwrap();
        runtime.product_analytics = Some(statistics.clone());
        for registration in &mut runtime.snapshot.ui_state.device_registrations {
            if registration.id == DEVICE {
                registration.origin = crate::model::LinkOrigin::Peer {
                    key: key.clone(),
                    switched: false,
                };
            }
        }
        runtime.snapshot.navigator.peers = vec![machine(path)];
        runtime.close_device_host(DEVICE, "fixture reconnect");
        runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
        runtime.begin_device_connect(DEVICE);
        let generation = runtime.device_host_generation(DEVICE);
        let mut connected = established(helper.clone(), None);
        connected.kit = Some(Ok(Box::new(installed())));
        runtime.ingest_host_established(
            DEVICE,
            generation,
            Ok(hosts::HostReady::Dialed(Box::new(connected))),
        );
        runtime.refresh_device_snapshots();
        drop(runtime);
        settle(&shared);
    }
    assert_eq!(
        *statistics.0.lock().unwrap(),
        [Event::DeviceConnected {
            outcome: DeviceOutcome::Ready,
            platform: DevicePlatform::MacosAarch64,
            path: Some(DevicePath::Ssh),
        }]
    );
}

/// An unreachable device is retried every minute while it stays off; only
/// a change of outcome is sent, so its retries count as one failure.
#[test]
fn device_connect_statistics_send_only_a_changed_outcome() {
    use crate::product_analytics::{DeviceFailure, DeviceOutcome, DevicePlatform, Event};
    let shared = with_consent(None);
    let statistics = Arc::new(DeviceStatistics::default());
    let helper = KitDevice::answering(Ok(installed()));
    let unreachable = crate::remote::EstablishError::Ssh(hide_node_link::device::SshFailure {
        problem: hide_node_link::device::SshProblem::Unreachable,
        detail: "ssh: connect to host 192.0.2.1 port 22: Operation timed out".to_owned(),
    });
    let fail = |times: usize| {
        let mut runtime = shared.lock().unwrap();
        for _ in 0..times {
            runtime.begin_device_connect(DEVICE);
            runtime.fail_device_connect(DEVICE, &unreachable);
        }
    };
    let ready = || {
        let mut runtime = shared.lock().unwrap();
        runtime.close_device_host(DEVICE, "fixture reconnect");
        runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
        runtime.begin_device_connect(DEVICE);
        let generation = runtime.device_host_generation(DEVICE);
        let mut connected = established(helper.clone(), None);
        connected.kit = Some(Ok(Box::new(installed())));
        runtime.ingest_host_established(
            DEVICE,
            generation,
            Ok(hosts::HostReady::Dialed(Box::new(connected))),
        );
    };
    shared.lock().unwrap().product_analytics = Some(statistics.clone());
    fail(3);
    ready();
    settle(&shared);
    fail(2);
    let failed = Event::DeviceConnected {
        outcome: DeviceOutcome::Failed(DeviceFailure::Ssh(
            hide_node_link::device::SshProblem::Unreachable,
        )),
        platform: DevicePlatform::Unknown,
        path: None,
    };
    assert_eq!(
        *statistics.0.lock().unwrap(),
        [
            failed,
            Event::DeviceConnected {
                outcome: DeviceOutcome::Ready,
                platform: DevicePlatform::MacosAarch64,
                path: None,
            },
            failed,
        ]
    );
}

/// A paired machine that sleeps and wakes for a moment every quarter hour,
/// or whose Hide stops and starts, on any system, is away between its
/// wakes, which is no outcome: it sends one ready however often it comes
/// and goes, and no failure, neither for the retry after its link ended nor
/// for the operator's retry while it is away.
#[test]
fn a_paired_machine_that_comes_and_goes_sends_one_ready_and_no_failure() {
    use crate::peer_machines::{PeerMachine, PeerOpens, PeerPath};
    use crate::product_analytics::{DeviceOutcome, DevicePath, DevicePlatform, Event};
    use hide_node_link::device::{EstablishError, PEER_NOT_CONNECTED, RemoteError, RemoteStage};
    let shared = with_consent(None);
    let statistics = Arc::new(DeviceStatistics::default());
    let key = "ab".repeat(32);
    let machine = |connected: bool| PeerMachine {
        key: key.clone(),
        device_id: DEVICE.to_owned(),
        name: "Studio".to_owned(),
        named: false,
        system: None,
        opens: Some(PeerOpens::Active),
        opened_by: None,
        connected,
        settings_copy: false,
        usage_days: false,
        agent_catalog: false,
        project_kind: false,
        bot_talk: false,
        bot_asks: false,
        path: connected.then_some(PeerPath::Relay),
        reason: None,
        update: None,
        hide: None,
        wsl: None,
        helper_device: None,
        ssh: None,
    };
    {
        let mut runtime = shared.lock().unwrap();
        runtime.product_analytics = Some(statistics.clone());
        for registration in &mut runtime.snapshot.ui_state.device_registrations {
            if registration.id == DEVICE {
                registration.origin = crate::model::LinkOrigin::Peer {
                    key: key.clone(),
                    switched: false,
                };
            }
        }
    }
    for _ in 0..3 {
        let helper = KitDevice::answering(Ok(installed()));
        // Awake: its connection is up and the dial reaches its node.
        {
            let mut runtime = shared.lock().unwrap();
            runtime.snapshot.navigator.peers = vec![machine(true)];
            runtime.close_device_host(DEVICE, "fixture reconnect");
            runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
            runtime.begin_device_connect(DEVICE);
            let generation = runtime.device_host_generation(DEVICE);
            let mut connected = established(helper.clone(), None);
            connected.kit = Some(Ok(Box::new(installed())));
            runtime.ingest_host_established(
                DEVICE,
                generation,
                Ok(hosts::HostReady::Dialed(Box::new(connected))),
            );
        }
        settle(&shared);
        // Asleep: its connection and then its link end, the retry the
        // link's end scheduled finds it away, and so does the operator's.
        let mut runtime = shared.lock().unwrap();
        runtime.snapshot.navigator.peers = vec![machine(false)];
        let generation = runtime.device_host_generation(DEVICE);
        runtime.ingest_host_closed(DEVICE, generation, "fixture sleep".to_owned());
        runtime.tick_device_hosts(u64::MAX);
        assert!(runtime.device_host_away(DEVICE));
        runtime.start_device_host(DEVICE, hosts::HostAttempt::Operator);
        runtime.begin_device_connect(DEVICE);
        let generation = runtime.device_host_generation(DEVICE);
        runtime.ingest_host_established(
            DEVICE,
            generation,
            Err(EstablishError::Connect(RemoteError::new(
                "peer-connection",
                DEVICE,
                RemoteStage::Reconnect,
                PEER_NOT_CONNECTED,
                true,
                false,
            ))),
        );
        assert!(runtime.device_host_away(DEVICE));
    }
    assert_eq!(
        *statistics.0.lock().unwrap(),
        [Event::DeviceConnected {
            outcome: DeviceOutcome::Ready,
            platform: DevicePlatform::MacosAarch64,
            path: Some(DevicePath::Relay),
        }]
    );
}

/// A failed install settles once; status reads do not count it again, and
/// the next connection is an attempt of its own that can succeed.
#[test]
fn device_connect_statistics_settle_failure_and_retry_once() {
    use crate::product_analytics::{DeviceFailure, DeviceOutcome, DevicePlatform, Event};
    let helper = KitDevice::answering(Err("private kit failure detail".to_owned()));
    let shared = with_consent(Some(helper.clone()));
    let statistics = Arc::new(DeviceStatistics::default());
    {
        let mut runtime = shared.lock().unwrap();
        runtime.product_analytics = Some(statistics.clone());
        // This fixture starts at the helper boundary of an admitted SSH dial.
        runtime.begin_device_connect(DEVICE);
        runtime.device_connect_platform(DEVICE, "macos", "aarch64");
        runtime.queue_device_kit(DEVICE, KitJob::Apply(hide_kit::Scope::automatic()));
    }
    settle(&shared);
    assert_eq!(
        *statistics.0.lock().unwrap(),
        [Event::DeviceConnected {
            outcome: DeviceOutcome::Failed(DeviceFailure::KitFailed),
            platform: DevicePlatform::MacosAarch64,
            path: None,
        }]
    );
    *helper.answer.lock().unwrap() = Ok(installed());
    shared
        .lock()
        .unwrap()
        .queue_device_kit(DEVICE, KitJob::Status);
    settle(&shared);
    assert_eq!(statistics.0.lock().unwrap().len(), 1);
    {
        let mut runtime = shared.lock().unwrap();
        // The fixture has no SSH transport, so it supplies the reconnect's
        // result and admits the attempt its outbound worker would.
        runtime.close_device_host(DEVICE, "fixture reconnect");
        runtime.start_device_host(DEVICE, hosts::HostAttempt::Background);
        runtime.begin_device_connect(DEVICE);
        let generation = runtime.device_host_generation(DEVICE);
        let mut connected = established_with_terminals();
        connected.kit = Some(Ok(Box::new(installed())));
        runtime.ingest_host_established(
            DEVICE,
            generation,
            Ok(hosts::HostReady::Dialed(Box::new(connected))),
        );
    }
    settle(&shared);
    assert_eq!(
        *statistics.0.lock().unwrap(),
        [
            Event::DeviceConnected {
                outcome: DeviceOutcome::Failed(DeviceFailure::KitFailed),
                platform: DevicePlatform::MacosAarch64,
                path: None,
            },
            Event::DeviceConnected {
                outcome: DeviceOutcome::Ready,
                platform: DevicePlatform::MacosAarch64,
                path: None,
            },
        ]
    );
}

/// A failure before SSH can report a platform still has one bounded outcome.
#[test]
fn device_connect_statistics_include_early_install_failure() {
    use crate::product_analytics::{DeviceFailure, DeviceOutcome, DevicePlatform, Event};
    let mut runtime = runtime();
    let statistics = Arc::new(DeviceStatistics::default());
    runtime.product_analytics = Some(statistics.clone());
    runtime.dispatch_json(
        &serde_json::to_vec(&serde_json::json!({
            "schema_version": SCHEMA_VERSION, "kind": "register_device",
            "payload": { "label": "private label", "ssh_alias": "private-host" },
        }))
        .unwrap(),
    );
    runtime.refresh_device_snapshots();
    runtime.snapshot();
    assert_eq!(
        *statistics.0.lock().unwrap(),
        [Event::DeviceConnected {
            outcome: DeviceOutcome::Failed(DeviceFailure::NoTransport),
            platform: DevicePlatform::Unknown,
            path: None,
        }]
    );
}

/// An inbound node performs no outbound bootstrap, including its kit Retry.
#[test]
fn device_connect_statistics_exclude_inbound_retry() {
    let helper = KitDevice::answering(Err("private detail".to_owned()));
    let shared = with_consent(Some(helper.clone()));
    let statistics = Arc::new(DeviceStatistics::default());
    {
        let mut runtime = shared.lock().unwrap();
        runtime.product_analytics = Some(statistics.clone());
        runtime
            .snapshot
            .ui_state
            .device_registrations
            .iter_mut()
            .find(|registration| registration.id == DEVICE)
            .unwrap()
            .origin = crate::model::LinkOrigin::Inbound;
        runtime.queue_device_kit(DEVICE, KitJob::Apply(hide_kit::Scope::automatic()));
    }
    settle(&shared);
    *helper.answer.lock().unwrap() = Ok(installed());
    dispatch(
        &shared,
        "kit_reinstall",
        serde_json::json!({ "device_id": DEVICE }),
    );
    settle(&shared);
    assert!(statistics.0.lock().unwrap().is_empty());
}

/// PRD wsl-device B27: a device's link ends when the core stops, and with
/// it what the link owns on this machine, a WSL distribution's `wsl.exe`.
#[test]
fn a_connected_device_link_ends_when_the_core_stops() {
    let helper = KitDevice::answering(Ok(report(&[])));
    let shared = device_runtime(None, Some(Arc::clone(&helper)));
    let (core, _notifier) = crate::Core::for_runtime_fixture(Arc::clone(&shared));
    assert_eq!(helper.closed_reason(), None);
    drop(core);
    assert_eq!(helper.closed_reason().as_deref(), Some("core stopping"));
}

/// A device's profiles reach its row with their variables' names only, and
/// each pass's judgment of a profile counts only for the version the row
/// holds (PRD agent-profiles D-04, D-30).
#[test]
fn a_devices_profiles_reach_its_row_and_a_judgment_of_an_older_version_is_dropped() {
    let helper = KitDevice::answering(Ok(report(&[(ComponentId::Cli, ComponentState::Installed)])));
    *helper.profiles.lock().unwrap() = Some(serde_json::json!({
        "version": 4,
        "profiles": [{
            "id": "p-1",
            "kind": "claude-code",
            "name": "work",
            "account": {"folder": "/home/me/work/"},
            "env_keys": ["ANTHROPIC_BASE_URL"],
            "version": 3,
            "place": {
                "kind": "own",
                "folder": "/home/me/work",
                "hook": {"state": "installed", "reason": null, "location": "/home/me/work/settings.json"}
            }
        }],
        "defaults": {"claude-code": "p-1"}
    }));
    let shared = with_consent(Some(Arc::clone(&helper)));

    shared
        .lock()
        .unwrap()
        .queue_device_kit(DEVICE, KitJob::Apply(hide_kit::Scope::automatic()));
    settle(&shared);

    let profiles = kit(&shared).profiles.expect("the profiles were read");
    assert_eq!(profiles.state, crate::model::ProfilesState::Listed);
    assert_eq!(profiles.version, 4);
    assert_eq!(
        profiles.defaults.get("claude-code").map(String::as_str),
        Some("p-1")
    );
    let row = &profiles.profiles[0];
    assert_eq!(row.account.as_deref(), Some("/home/me/work/"));
    assert_eq!(row.env_keys, ["ANTHROPIC_BASE_URL"]);
    assert_eq!(row.install, Some(crate::model::ProfileInstall::Own));
    assert_eq!(
        row.hook.as_ref().map(|hook| hook.state),
        Some(ComponentState::Installed)
    );

    let judged = |version: u64| {
        let mut answer = report(&[(ComponentId::Cli, ComponentState::Installed)]);
        answer.profiles = vec![hide_kit::ProfileReport {
            id: hide_agent_adapter::ProfileId("p-1".to_owned()),
            version,
            place: hide_kit::ProfilePlace::Own {
                folder: "/home/me/work".to_owned(),
                hook: Some(hide_kit::PieceReport {
                    state: ComponentState::Failed,
                    reason: None,
                    why: None,
                    location: None,
                }),
                skill: None,
            },
        }];
        shared.lock().unwrap().ingest_kit_report(DEVICE, &answer);
        kit(&shared).profiles.unwrap().profiles[0]
            .hook
            .as_ref()
            .map(|hook| hook.state)
    };
    assert_eq!(judged(2), Some(ComponentState::Installed), "a late answer");
    assert_eq!(judged(3), Some(ComponentState::Failed));
}

/// A device whose node keeps no profiles, or predates them, offers only each
/// agent's built-in default profile.
#[test]
fn a_device_that_keeps_no_profiles_reads_as_unsupported() {
    let helper = KitDevice::answering(Ok(report(&[(ComponentId::Cli, ComponentState::Installed)])));
    let shared = with_consent(Some(Arc::clone(&helper)));

    shared
        .lock()
        .unwrap()
        .queue_device_kit(DEVICE, KitJob::Apply(hide_kit::Scope::automatic()));
    settle(&shared);

    let profiles = kit(&shared).profiles.expect("the profiles were asked");
    assert_eq!(profiles.state, crate::model::ProfilesState::Unsupported);
    assert!(profiles.profiles.is_empty());
}

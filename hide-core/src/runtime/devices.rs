//! The registered SSH devices: each one's connection is opened when it is
//! registered or when the core starts, torn down when it is removed, and
//! probed stage by stage when the operator asks for a test.
//!
//! Settings holds only a label and an SSH alias for a device. Everything else
//! is asked of the host: the alias resolves through `~/.ssh/config`, and the
//! device's engine rides the node's link, so no path of another machine is
//! ever written down here.

use std::sync::Arc;

use super::*;
use crate::model::{
    DeviceRegistration, DeviceTestSnapshot, DeviceTestStageSnapshot, RemoteFileListSnapshot,
    RemoteStatusSnapshot,
};
use crate::remote::{Arrived, CapabilityReport, CapabilityState, DeviceTransport, DialedTransport};

/// Where a registration's link comes from.
enum Source {
    Arrived(Box<Arrived>),
    Ssh(String),
    Wsl(String),
    /// A paired machine, by its connection key.
    Peer(String),
}

/// How the core reaches a connected device: over a dial of its own, or over
/// the link a node that dials in brought.
#[derive(Clone)]
pub(crate) enum DeviceReach {
    Dialed(Arc<dyn DialedTransport>),
    /// Held, never read: the node's link lives while the device is
    /// registered and closes when this last handle drops.
    Inbound(
        #[expect(dead_code, reason = "held so the inbound link lives")] Arc<dyn DeviceTransport>,
    ),
}

/// Why a device's connection is retired. A removed device keeps nothing of
/// the core's; a retried one is the same device on a new attempt, so what is
/// about the device and not about the attempt stays: the state it last
/// reported, when it first stopped answering, and the kit work queued for it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Retiring {
    Removed,
    Retried,
}

pub(super) struct RemoteDeviceConnection {
    pub(super) transport: DeviceReach,
    /// `None` when the coordinator could not be started; the status entry
    /// then carries why.
    pub(super) sync: Option<session_sync::SessionSyncHandle>,
    /// True while a connection test runs; one test per device at a time, so
    /// a second click cannot stack SSH handshakes behind the first.
    test_in_flight: bool,
}

impl Runtime {
    /// Whether `device` answers this core: this machine always does, another
    /// device while its link is connected.
    pub(super) fn device_answers(&self, device: &str) -> bool {
        device == self.node.as_str()
            || self
                .snapshot
                .status
                .remote
                .iter()
                .any(|remote| remote.target_id == device && remote.state == "connected")
    }

    pub(super) fn refresh_remote_topology(&self, device: &str) -> bool {
        if let Some(sync) = self
            .remote_connections
            .get(device)
            .and_then(|connection| connection.sync.as_ref())
        {
            sync.republish_waker().refresh_topology()
        } else {
            false
        }
    }
    /// Makes a registered device the one in front: its checkouts, panes and
    /// files are what the shell shows next.
    pub(super) fn bring_device_forward(&mut self, device_id: String) {
        self.change_look(|runtime| runtime.bring_device_forward_steps(device_id));
    }

    /// The steps of `bring_device_forward`, which runs them as one selection (`look.rs`).
    fn bring_device_forward_steps(&mut self, device_id: String) {
        if !self
            .snapshot
            .navigator
            .devices
            .iter()
            .any(|device| device.id == device_id)
        {
            self.set_error(
                "device.unknown",
                format!("Device {device_id} is not registered"),
                false,
            );
            return;
        }
        let local = device_id == self.node.as_str();
        self.set_front_device(Some(device_id));
        self.yield_surface_to_terminal();
        if local {
            self.return_keyboard_to_local_pane();
        }
        self.reconcile_remote_terminal_selection();
        self.sync_recent_closed_snapshot();
        self.persist_current_ui_state();
    }

    /// Whether `device_id` is already the device in front.
    pub(super) fn device_in_front(&self, device_id: &str) -> bool {
        self.look.front().unwrap_or(self.node.as_str()) == device_id
    }

    /// Connects every device the persisted registrations name. Called once,
    /// after the worker context exists, because a coordinator reports back
    /// through it.
    pub fn connect_registered_devices(&mut self) -> bool {
        let registrations = self.snapshot.ui_state.device_registrations.clone();
        let mut changed = false;
        for registration in &registrations {
            changed |=
                self.connect_remote_device(registration, super::hosts::HostAttempt::Background);
        }
        changed
    }

    /// Opens the remote status entry for a device and starts its coordinator.
    /// A device that cannot be started still gets its entry, carrying the
    /// reason, so the row never reads as "not attempted".
    pub(super) fn connect_remote_device(
        &mut self,
        registration: &DeviceRegistration,
        attempt: super::hosts::HostAttempt,
    ) -> bool {
        let device_id = registration.id.clone();
        if self.remote_connections.contains_key(&device_id) {
            return false;
        }
        // A node that dials this core has a connection only once it has
        // brought its link; until then its row reads not connected.
        let source = match &registration.origin {
            LinkOrigin::Inbound => match self.inbound_arrivals.remove(&device_id) {
                Some(arrived) => Source::Arrived(Box::new(arrived)),
                None => return false,
            },
            // A paired machine whose grant is paused, or not confirmed yet,
            // is opened when the grant is active (`peer_devices`).
            LinkOrigin::Peer { key, .. } if !self.peer_opens(key) => return false,
            LinkOrigin::Peer { key, .. } => Source::Peer(key.clone()),
            LinkOrigin::Dialed { ssh_alias, .. } => Source::Ssh(ssh_alias.clone()),
            LinkOrigin::Wsl { distro } => Source::Wsl(distro.clone()),
        };
        if !self
            .snapshot
            .status
            .remote
            .iter()
            .any(|status| status.target_id == device_id)
        {
            self.snapshot.status.remote.push(RemoteStatusSnapshot {
                target_id: device_id.clone(),
                state: "not_connected".to_owned(),
                message: Some("Waiting for the first remote connection attempt".to_owned()),
                session: None,
                files: RemoteFileListSnapshot::idle(),
                catalog: Default::default(),
                unreachable_since_unix_ms: Some(unix_milliseconds()),
            });
        }
        // A device that is not yet, or no longer, the machine its id names
        // opens no link (`device_names`).
        if let Some(reason) = self.device_name_hold(registration) {
            self.begin_device_connect(&device_id);
            self.fail_device_connect_before_link(
                &device_id,
                crate::product_analytics::DeviceFailure::MachineName,
            );
            crate::diagnostic!(serde_json::json!({
                "component": "remote_session_sync",
                "kind": "device.name_held",
                "target": device_id,
                "message": reason,
            }));
            return self.ingest_remote_session(
                &device_id,
                Err(live::SessionFetchError::Unreachable(reason)),
            );
        }
        let started = (|| {
            // A registration from before ids were checked, or one a shell
            // wrote into the UI state, is refused here too: its panes' ids
            // would overlap another device's.
            if !hide_node_link::address::device_id_is_unambiguous(&device_id) {
                return Err("This device's id contains \":\", so its panes cannot be told apart from another device's; remove it and register it under another id".to_owned());
            }
            let (transport, arrived) = match source {
                Source::Arrived(arrived) => {
                    let Arrived {
                        transport,
                        node,
                        hear_close,
                    } = *arrived;
                    (DeviceReach::Inbound(transport), Some((node, hear_close)))
                }
                Source::Wsl(distro) => (
                    DeviceReach::Dialed(self.devices.wsl_transport(&device_id, &distro)?),
                    None,
                ),
                Source::Peer(key) => (
                    DeviceReach::Dialed(self.devices.peer_transport(&device_id, &key)?),
                    None,
                ),
                Source::Ssh(ssh_alias) => {
                    let home_path = self.home_path.as_ref().ok_or_else(|| {
                        "HOME is unavailable, so the SSH config cannot be resolved".to_owned()
                    })?;
                    let transport = self.devices.transport(home_path, &device_id, &ssh_alias)?;
                    (DeviceReach::Dialed(transport), None)
                }
            };
            // The device's engine opens once its node is ready
            // (`own_devices`).
            Ok::<_, String>((transport, arrived))
        })();
        let (transport, arrived) = match started {
            Ok(parts) => parts,
            Err(message) => {
                if registration.origin.core_redials() {
                    self.begin_device_connect(&device_id);
                    self.fail_device_connect_before_link(
                        &device_id,
                        crate::product_analytics::DeviceFailure::NoTransport,
                    );
                }
                crate::diagnostic!(serde_json::json!({
                    "component": "remote_session_sync",
                    "kind": "device.connect_failed",
                    "target": device_id,
                    "message": message,
                }));
                return self.ingest_remote_session(
                    &device_id,
                    Err(live::SessionFetchError::Unreachable(message)),
                );
            }
        };
        if self.worker_context.is_none() {
            if registration.origin.core_redials() {
                self.begin_device_connect(&device_id);
                self.fail_device_connect_before_link(
                    &device_id,
                    crate::product_analytics::DeviceFailure::WorkerUnavailable,
                );
            }
            return self.ingest_remote_session(
                &device_id,
                Err(live::SessionFetchError::Unreachable(
                    "The remote session worker is unavailable".to_owned(),
                )),
            );
        }
        self.install_remote_file_transport(device_id.clone(), transport.clone());
        self.remote_connections.insert(
            device_id.clone(),
            RemoteDeviceConnection {
                transport,
                sync: None,
                test_in_flight: false,
            },
        );
        let host_changed = match arrived {
            Some((node, hear_close)) => self.start_arrived_host(&device_id, node, hear_close),
            None => self.start_device_host(&device_id, attempt),
        };
        host_changed || self.refresh_device_snapshots()
    }

    /// Starts the coordinator of `registration`'s session on `engine`: what
    /// the device's engine says reaches the core through it. Answers the
    /// handle, `None` when it could not start, and whether the row changed.
    pub(super) fn spawn_remote_sync(
        &mut self,
        registration: &DeviceRegistration,
        engine: crate::engine::SharedEngine,
    ) -> (Option<session_sync::SessionSyncHandle>, bool) {
        let device_id = registration.id.clone();
        let Some(context) = self.worker_context.clone() else {
            return (None, false);
        };
        let mut sync_context = session_sync::SessionSyncContext::remote(
            device_id.clone(),
            registration.label.clone(),
            engine,
            context.runtime.clone(),
            context.notifier.clone(),
            // Every device's pull requests are read with this machine's
            // login, by the repository its checkout's `origin` names.
            self.own_node(),
        );
        // Its machine is read through its node, as this machine is through
        // its own: a node that dials in, and a WSL distribution of this PC.
        if registration.origin.reports_own_facts() {
            sync_context = sync_context.dialed_in(super::inbound::InboundLink::for_device(
                &device_id,
                context.runtime.clone(),
            ));
        }
        match session_sync::spawn(sync_context, None) {
            Ok(handle) => (Some(handle), false),
            Err(message) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "remote_session_sync",
                    "kind": "coordinator.spawn_failed",
                    "target": device_id,
                    "message": message,
                }));
                let changed = self.ingest_remote_session(
                    &device_id,
                    Err(live::SessionFetchError::Unreachable(message)),
                );
                (None, changed)
            }
        }
    }

    pub(super) fn ingest_device_machine_id(
        &mut self,
        target_id: &str,
        result: Result<String, String>,
    ) -> bool {
        let identity_changed = match result {
            Ok(machine_id) => {
                let changed = self.device_machine_ids.get(target_id) != Some(&machine_id);
                self.device_machine_ids
                    .insert(target_id.to_owned(), machine_id);
                changed
            }
            Err(message) => {
                let removed = self.device_machine_ids.remove(target_id).is_some();
                crate::diagnostic!(serde_json::json!({
                    "component": "lineage",
                    "kind": "machine_identity_unavailable",
                    "target": target_id,
                    "message": message,
                }));
                removed
            }
        };
        identity_changed | self.refresh_agent_lineage()
    }

    /// Forgets what the core holds for a device's connection: its
    /// coordinator, transports, status entry, pending operations and
    /// projected panes. What its helper answered about its directories stays
    /// (`forget_device_catalog`). The coordinator is joined later, off the
    /// lock, by whoever drains `take_retired_remote_syncs`.
    pub(super) fn disconnect_remote_device(&mut self, device_id: &str, why: Retiring) {
        self.device_machine_ids.remove(device_id);
        self.agents_in_background.forget(device_id);
        self.device_ports.remove(device_id);
        self.device_disk.remove(device_id);
        self.forget_disk_sweep(device_id);
        self.device_github.remove(device_id);
        self.device_github_reads
            .retain(|(device, _), _| device != device_id);
        self.device_github_read_generation
            .retain(|(device, _), _| device != device_id);
        self.device_github_over_limit.remove(device_id);
        self.mission_folder_reads
            .retain(|folder| folder.device != device_id);
        self.forget_device_host(device_id, why);
        if let Some(connection) = self.remote_connections.remove(device_id)
            && let Some(sync) = connection.sync
        {
            self.retired_remote_syncs.push(sync);
        }
        self.remote_controls.remove(device_id);
        self.terminals.remove_device(device_id);
        self.remote_file_transports.remove(device_id);
        self.remote_connection_generations.remove(device_id);
        self.remote_operations
            .retain(|(target_id, _), _| target_id != device_id);
        self.remote_tab_creations_in_flight
            .retain(|(target_id, _, _, _)| target_id != device_id);
        self.remote_device_tests.remove(device_id);
        if matches!(why, Retiring::Removed) {
            self.device_switches.remove(device_id);
            self.device_not_carried.remove(device_id);
            self.device_switch_steps.remove(device_id);
            self.snapshot.ui_state.device_switch_opens.remove(device_id);
        }
        match why {
            Retiring::Removed => self
                .snapshot
                .status
                .remote
                .retain(|status| status.target_id != device_id),
            // The row reports the new attempt, not the failure of the last
            // one, and keeps the last session and the age of the outage.
            Retiring::Retried => {
                if let Some(status) = self
                    .snapshot
                    .status
                    .remote
                    .iter_mut()
                    .find(|status| status.target_id == device_id)
                {
                    status.state = "not_connected".to_owned();
                    status.message = Some("Reconnecting to the device".to_owned());
                }
            }
        }
        self.refresh_start_profile_catalog();
        self.reconcile_remote_terminal_panes(device_id, &HashSet::new(), &HashSet::new());
        if self.look.front() == Some(device_id) {
            self.set_front_device(Some(self.node.as_str().to_owned()));
            self.snapshot.ui_state.focused_device_id = None;
            self.return_keyboard_to_local_pane();
            self.sync_recent_closed_snapshot();
        }
        self.refresh_agent_lineage();
    }

    /// The device rows after a registration changed. The projects, their
    /// tabs and the focus do not depend on device registrations, so they stay
    /// as the last session projection drew them: rebuilding the whole catalog
    /// here dropped every checkout's tabs until the next session publish, and
    /// the canvas read "no tab" after a device was added or removed. The agent
    /// counts are the projection's too and carry over.
    pub(super) fn rebuild_device_rows(&mut self) {
        let counts = self
            .snapshot
            .navigator
            .devices
            .iter()
            .map(|device| (device.id.clone(), device.agent_count))
            .collect::<HashMap<_, _>>();
        let mut devices = workspace::devices(
            &self.node,
            self.machine_name.as_deref(),
            &self.snapshot.ui_state,
        );
        for device in &mut devices {
            if let Some(count) = counts.get(&device.id) {
                device.agent_count = *count;
            }
        }
        self.snapshot.navigator.devices = devices;
        // Which paired machine is a helper device here follows the
        // registrations, as the rows do.
        let mut peers = std::mem::take(&mut self.snapshot.navigator.peers);
        self.name_helper_devices(&mut peers);
        self.snapshot.navigator.peers = peers;
        self.refresh_device_snapshots();
        self.refresh_agent_scopes();
    }

    /// A fresh connection attempt for a registered device that is not
    /// connected: the old coordinator and transports are retired and a new
    /// one starts, so the row reports this attempt rather than a cached one.
    /// Nothing on the host is touched, and the operator's device focus stays.
    pub(super) fn retry_remote_device(&mut self, device_id: &str) -> bool {
        let Some(registration) = self
            .snapshot
            .ui_state
            .device_registrations
            .iter()
            .find(|registration| registration.id == device_id)
            .cloned()
        else {
            self.set_error(
                "remote.unknown_target",
                format!("Device {device_id} is not registered"),
                false,
            );
            return true;
        };
        if !registration.origin.core_redials() {
            self.set_error(
                "remote.retry_inbound",
                "This machine connects to the core itself; it reconnects when it can reach the core",
                false,
            );
            return true;
        }
        if self
            .snapshot
            .status
            .remote
            .iter()
            .any(|status| status.target_id == device_id && status.state == "connected")
        {
            self.set_error(
                "remote.retry_connected",
                format!("Device {device_id} is already connected"),
                false,
            );
            return true;
        }
        // A renamed device waits for the save that holds its new id, and a
        // switched one for the save that holds its new connection; the
        // retry asks for that save again, and the save connects it.
        if self.device_names_saving.contains_key(device_id)
            || self.device_switch_saving.contains_key(device_id)
        {
            self.persist_current_ui_state();
            return true;
        }
        let focused_device = self.look.front().map(str::to_owned);
        let persisted_focus = self.snapshot.ui_state.focused_device_id.clone();
        // One selection: the device in front stays there while its link is
        // dialed again, so the local front the disconnect passes through is
        // never read as a look (`look.rs`).
        self.change_look(|runtime| {
            runtime.disconnect_remote_device(device_id, Retiring::Retried);
            runtime.set_front_device(focused_device);
            runtime.snapshot.ui_state.focused_device_id = persisted_focus;
        });
        self.push_diagnostic(
            "device.retry",
            format!("Reconnecting SSH device {device_id}"),
        );
        self.connect_remote_device(&registration, super::hosts::HostAttempt::Operator);
        self.refresh_device_snapshots();
        true
    }

    pub(crate) fn take_retired_remote_syncs(&mut self) -> Vec<session_sync::SessionSyncHandle> {
        std::mem::take(&mut self.retired_remote_syncs)
    }

    /// Every coordinator the runtime still owns, for the FFI layer to join
    /// before the runtime itself is dropped.
    pub(crate) fn take_remote_syncs(&mut self) -> Vec<session_sync::SessionSyncHandle> {
        let mut handles = self.take_retired_remote_syncs();
        handles.extend(
            self.remote_connections
                .values_mut()
                .filter_map(|connection| connection.sync.take()),
        );
        handles
    }

    /// Runs the staged capability test for a device on a worker thread and
    /// shows it as `running` until the report lands.
    pub(super) fn start_device_test(&mut self, device_id: &str) -> bool {
        let Some(connection) = self.remote_connections.get_mut(device_id) else {
            self.set_error(
                "device.not_connected",
                format!("Device {device_id} has no connection to test; remove and add it again"),
                false,
            );
            return true;
        };
        if connection.test_in_flight {
            self.set_error(
                "device.test_in_flight",
                format!("A connection test for {device_id} is already running"),
                false,
            );
            return true;
        }
        let Some(context) = self.worker_context.clone() else {
            self.set_error(
                "device.test_worker_unavailable",
                "The connection test worker is unavailable",
                true,
            );
            return true;
        };
        // A node that dials in has no connection of the core's to test; its
        // row reports its link as it is.
        let DeviceReach::Dialed(transport) = &connection.transport else {
            self.set_error(
                "device.test_inbound",
                "This machine connects to the core itself; test it from its own side",
                false,
            );
            return true;
        };
        let transport = Arc::clone(transport);
        connection.test_in_flight = true;
        self.remote_device_tests.insert(
            device_id.to_owned(),
            DeviceTestSnapshot {
                state: "running".to_owned(),
                checked_at_unix_ms: None,
                stages: Vec::new(),
            },
        );
        self.push_diagnostic(
            "device.connection_test_requested",
            format!(
                "Connection test requested for {device_id}; SSH credentials remain outside hide"
            ),
        );
        let worker_device_id = device_id.to_owned();
        let spawned = thread::Builder::new()
            .name(format!("hide-core-device-test-{device_id}"))
            .spawn(move || {
                let report = transport.capability_test("device-connection-test");
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                let changed = match runtime.lock() {
                    Ok(mut guard) => guard.ingest_device_test(&worker_device_id, &report),
                    Err(_) => return,
                };
                drop(runtime);
                if changed {
                    context.notifier.notify();
                }
            });
        if let Err(error) = spawned {
            if let Some(connection) = self.remote_connections.get_mut(device_id) {
                connection.test_in_flight = false;
            }
            self.remote_device_tests.remove(device_id);
            self.set_error(
                "device.test_worker_unavailable",
                format!("The connection test could not start: {error}"),
                true,
            );
        }
        self.refresh_device_snapshots();
        true
    }

    pub(crate) fn ingest_device_test(
        &mut self,
        device_id: &str,
        report: &CapabilityReport,
    ) -> bool {
        let Some(connection) = self.remote_connections.get_mut(device_id) else {
            // Removed while the test ran; the answer has no row to land on.
            return false;
        };
        connection.test_in_flight = false;
        let stages = report
            .stages
            .iter()
            .map(|result| DeviceTestStageSnapshot {
                stage: result.stage.to_string(),
                state: match result.state {
                    CapabilityState::Pending => "pending",
                    CapabilityState::Passed => "passed",
                    CapabilityState::Failed { .. } => "failed",
                }
                .to_owned(),
                detail: result.detail.clone(),
            })
            .collect::<Vec<_>>();
        let passed = stages.iter().all(|stage| stage.state == "passed");
        self.remote_device_tests.insert(
            device_id.to_owned(),
            DeviceTestSnapshot {
                state: if passed { "passed" } else { "failed" }.to_owned(),
                checked_at_unix_ms: Some(unix_milliseconds()),
                stages,
            },
        );
        self.push_diagnostic(
            if passed {
                "device.connection_test_passed"
            } else {
                "device.connection_test_failed"
            },
            format!("Connection test for {device_id} finished"),
        );
        self.refresh_device_snapshots();
        true
    }

    /// Reads each remote device row off its remote status and last test. The
    /// rows are rebuilt with every catalog, so this is the one place their
    /// state comes from.
    pub(crate) fn refresh_device_snapshots(&mut self) -> bool {
        let kits = self
            .snapshot
            .navigator
            .devices
            .iter()
            .map(|device| (device.id.clone(), self.kit_view(&device.id)))
            .collect::<HashMap<_, _>>();
        let sign_ins = self
            .snapshot
            .navigator
            .devices
            .iter()
            .filter_map(|device| {
                self.device_sign_in_snapshot(&device.id)
                    .map(|sign_in| (device.id.clone(), sign_in))
            })
            .collect::<HashMap<_, _>>();
        let statuses = &self.snapshot.status.remote;
        let tests = &self.remote_device_tests;
        let mut changed = false;
        for device in &mut self.snapshot.navigator.devices {
            let kit = kits.get(&device.id).cloned().unwrap_or_default();
            if device.kit != kit {
                device.kit = kit;
                changed = true;
            }
            if device.kind != "remote" {
                continue;
            }
            let status = statuses.iter().find(|status| status.target_id == device.id);
            let host = self.device_hosts.get(&device.id);
            // The device's engine rides its node link, so a link that could
            // not start is why the session is away, in the words the attempt
            // ended with, also while the next attempt runs (PRD
            // system-ssh-device-link B13, B18, B19).
            let link_failure = host.and_then(|host| match &host.phase {
                hosts::HostPhase::Unavailable(_)
                | hosts::HostPhase::Unsupported(_)
                | hosts::HostPhase::IdentityChanged(_)
                | hosts::HostPhase::Away
                | hosts::HostPhase::Connecting => host.failure.clone(),
                _ => None,
            });
            let (state, message) = match status {
                Some(status) if status.state == "connected" => ("ready", None),
                Some(status) => ("unavailable", link_failure.or(status.message.clone())),
                None => ("unavailable", link_failure),
            };
            let problem = host
                .and_then(|host| {
                    host.problem.map(crate::model::DeviceProblem::of).or(host
                        .start_refused
                        .and_then(crate::model::DeviceProblem::of_start_refused))
                })
                .filter(|_| state != "ready")
                .map(|problem| problem.code().to_owned());
            let sign_in = sign_ins.get(&device.id).cloned();
            let test = tests.get(&device.id).cloned();
            let not_carried = self.device_not_carried.get(&device.id).copied();
            let switch_step = self.device_switch_steps.get(&device.id).copied();
            if device.state != state
                || device.message != message
                || device.problem != problem
                || device.sign_in != sign_in
                || device.test != test
                || device.not_carried != not_carried
                || device.switch_step != switch_step
            {
                device.state = state.to_owned();
                device.message = message;
                device.problem = problem;
                device.sign_in = sign_in;
                device.test = test;
                device.not_carried = not_carried;
                device.switch_step = switch_step;
                changed = true;
            }
        }
        let helper_root = Some(self.host_helper_root());
        if let Some(local) = self
            .snapshot
            .navigator
            .devices
            .iter_mut()
            .find(|device| device.kind != "remote")
            && (local.host.helper_root != helper_root
                || local.host.windows_drives != self.windows_drives)
        {
            local.host.helper_root = helper_root;
            // A rebuilt row starts without it: this machine's own, as a
            // device's helper reports its own.
            local.host.windows_drives = self.windows_drives.clone();
            changed = true;
        }
        let ids = self
            .snapshot
            .navigator
            .devices
            .iter()
            .filter(|device| device.kind == "remote")
            .map(|device| device.id.clone())
            .collect::<Vec<_>>();
        for id in ids {
            let host = self.host_snapshot(&id);
            if let Some(device) = self
                .snapshot
                .navigator
                .devices
                .iter_mut()
                .find(|device| device.id == id)
                && device.host != host
            {
                device.host = host;
                changed = true;
            }
        }
        changed
    }
}

/// Why a device was not registered or removed: `code` is the refusal the
/// shell's status line and the `hide device` answer both carry.
#[derive(Debug)]
pub(super) struct DeviceRefusal {
    pub(super) code: &'static str,
    pub(super) message: String,
}

/// The name a WSL distribution's device is given: `WSL Ubuntu` (D-20).
pub(super) fn wsl_device_label(distro: &str) -> String {
    format!("WSL {distro}")
}

/// The device id of the WSL distribution `distro`: `wsl-`, its name in
/// lowercase with any letter but a digit, an ASCII letter or `-` written as
/// `-`, and the first eight hex digits of the SHA-256 of the exact name. The
/// readable part only shows which distribution it is; the digest is what
/// tells two names apart, so no name's id can be written by another.
pub(super) fn wsl_device_id(distro: &str) -> String {
    use sha2::{Digest, Sha256};
    let name: String = distro
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let digest = Sha256::digest(distro.as_bytes());
    let short: String = digest[..4]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("wsl-{name}-{short}")
}

impl DeviceRefusal {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl Runtime {
    /// Registers an SSH device and starts its connection; the id it was
    /// registered under on success. Settings' Add, a Host's tile and
    /// `hide device add` all come here. The id is the alias's until the
    /// device's first connection names it by its machine's own id
    /// (`DeviceNaming::Pending`, `device_names`), so a caller reads the
    /// device back by its alias.
    pub(super) fn register_device(
        &mut self,
        payload: super::events::RegisterDevicePayload,
    ) -> Result<String, DeviceRefusal> {
        if let Some(distro) = payload.wsl_distro.as_deref() {
            if !payload.ssh_alias.trim().is_empty() {
                return Err(DeviceRefusal::new(
                    "device.invalid",
                    "A device is either an SSH alias or a WSL distribution",
                ));
            }
            return self
                .register_wsl_device(distro.trim(), payload.host_consent)
                .map(|registration| registration.id);
        }
        let label = payload.label.trim().to_owned();
        let ssh_alias = payload.ssh_alias.trim().to_owned();
        if label.is_empty() || ssh_alias.is_empty() {
            return Err(DeviceRefusal::new(
                "device.invalid",
                "Device label and SSH alias are required",
            ));
        }
        if !hide_node_link::device::ssh_alias_is_one_token(&ssh_alias) {
            return Err(DeviceRefusal::new(
                "device.invalid",
                "The SSH alias must be one Host name from ~/.ssh/config",
            ));
        }
        // Until its first connection the device goes by its alias, made
        // into an id no registration, this node or `local` holds.
        let id = crate::device_command::device_id_for(
            &ssh_alias,
            self.snapshot
                .ui_state
                .device_registrations
                .iter()
                .map(|device| device.id.as_str())
                .chain(std::iter::once(self.node.as_str())),
        );
        let registration = crate::model::DeviceRegistration {
            id: id.clone(),
            label,
            origin: crate::model::LinkOrigin::Dialed {
                ssh_alias: ssh_alias.clone(),
                naming: crate::model::DeviceNaming::Pending,
            },
            host_consent: payload.host_consent.then(|| self.new_host_consent()),
        };
        self.snapshot
            .ui_state
            .device_registrations
            .push(registration.clone());
        self.rebuild_device_rows();
        self.persist_current_ui_state();
        self.push_diagnostic(
            "device.registered",
            format!("Registered SSH device {id} ({ssh_alias})"),
        );
        self.connect_remote_device(&registration, super::hosts::HostAttempt::Operator);
        Ok(id)
    }

    /// Registers this PC's WSL distribution `distro` as the device
    /// `wsl-<distro>-<digest>` named `WSL <distro>` (PRD wsl-device D-20) and starts
    /// its connection, which installs Hide's helper there only when
    /// `consent` is given (B2, B4). One device per distribution. Add device
    /// and the first-run step's row both come here.
    pub(super) fn register_wsl_device(
        &mut self,
        distro: &str,
        consent: bool,
    ) -> Result<crate::model::DeviceRegistration, DeviceRefusal> {
        if !hide_platform::wsl::valid_distribution_name(distro) {
            return Err(DeviceRefusal::new(
                "device.invalid",
                format!("{distro:?} is not a WSL distribution name"),
            ));
        }
        let id = wsl_device_id(distro);
        let registrations = &self.snapshot.ui_state.device_registrations;
        if let Some(existing) = registrations.iter().find(|registration| {
            registration.id == id || registration.origin.wsl_distro() == Some(distro)
        }) {
            return Err(DeviceRefusal::new(
                "device.duplicate",
                format!("{distro} is already registered as {}", existing.label),
            ));
        }
        let registration = crate::model::DeviceRegistration {
            id: id.clone(),
            label: wsl_device_label(distro),
            origin: LinkOrigin::Wsl {
                distro: distro.to_owned(),
            },
            host_consent: consent.then(|| self.new_host_consent()),
        };
        self.snapshot
            .ui_state
            .device_registrations
            .push(registration.clone());
        self.rebuild_device_rows();
        self.persist_current_ui_state();
        self.push_diagnostic(
            "device.registered",
            format!("Registered WSL device {id} ({distro})"),
        );
        self.connect_remote_device(&registration, super::hosts::HostAttempt::Operator);
        Ok(registration)
    }

    /// Forgets a device and everything Hide recorded for it, takes Hide's
    /// kit off it when its helper is connected, and closes its connection.
    pub(super) fn remove_device(&mut self, device_id: &str) -> Result<(), DeviceRefusal> {
        if device_id == self.node.as_str() {
            return Err(DeviceRefusal::new(
                "device.local_remove_denied",
                "The core's own machine cannot be removed".to_owned(),
            ));
        }
        let Some(registration) = self
            .snapshot
            .ui_state
            .device_registrations
            .iter()
            .find(|device| device.id == device_id)
            .cloned()
        else {
            return Err(DeviceRefusal::new(
                "device.unknown",
                format!("Device {} is not registered", device_id),
            ));
        };
        self.snapshot
            .ui_state
            .device_registrations
            .retain(|device| device.id != device_id);
        self.delivery_panes.remove(device_id);
        self.forget_device_connect_outcome(device_id);
        self.device_names_saving.remove(device_id);
        self.device_switch_saving.remove(device_id);
        self.device_machine_bound.remove(device_id);
        // Hide's kit comes off the device on its own helper
        // connection, which the disconnect below leaves open for it.
        let kit_removal = self.queue_device_kit_removal(&registration);
        self.disconnect_remote_device(device_id, Retiring::Removed);
        self.forget_device_directories(device_id);
        // Removing a device removes Hide's own record of it: its
        // project registrations, expanded folders and file tabs. Its
        // panes, agents and folders are not touched.
        let theirs = |id: &str| crate::address::device_of(id) == Some(device_id);
        let device_fold = format!("cleanup/{}", device_id);
        self.snapshot.ui_state.session_open_folds.retain(|key| {
            let project = key.strip_prefix("asleep/").unwrap_or(key);
            !theirs(project) && *key != device_fold
        });
        let registrations = self.snapshot.ui_state.workspace_registrations.len();
        self.snapshot
            .ui_state
            .workspace_registrations
            .retain(|registration| registration.device_id != device_id);
        let registrations = registrations - self.snapshot.ui_state.workspace_registrations.len();
        let ui = &mut self.snapshot.ui_state;
        ui.device_expanded_paths.remove(device_id);
        ui.device_add_project_folders.remove(device_id);
        // Slot cards waiting for one of its panes would wait for good.
        ui.moving_cards
            .retain(|held| !held.pane.as_deref().is_some_and(theirs));
        let tabs = self
            .snapshot
            .editor
            .tabs
            .iter()
            .filter(|tab| theirs(&tab.checkout_id))
            .count();
        self.retire_device_editor_tabs(device_id);
        self.forget_device_views(device_id);
        self.forget_device_sleep(device_id);
        self.forget_device_launches(device_id);
        self.profile_holds.forget(device_id);
        self.wrapper_folders
            .retain(|(machine, _), _| machine != device_id);
        self.forget_recent_checkouts(|held| held.device_id == device_id);
        self.rebuild_device_rows();
        self.rebuild_tab_strips();
        self.persist_current_ui_state();
        self.push_diagnostic(
                "device.unregistered",
                format!(
                    "Unregistered device {}; forgot {registrations} project registrations and closed {tabs} file tabs; {}",
                    device_id,
                    match kit_removal {
                        Ok(()) => "Hide's kit is coming off the device".to_owned(),
                        Err(reason) => format!("Hide's kit stays on the device because {reason}"),
                    }
                ),
            );
        Ok(())
    }
}

impl Runtime {
    /// Gives a device this core dials the name the operator chose
    /// (Settings › Devices' ⋯ › Rename, `hide device rename`): the name its
    /// rail tile, its tabs and its row show. A paired machine is named in
    /// its pairing's records instead (hided's `Ask::Rename`), which the list
    /// of paired machines then carries here (`reconcile_peer_devices`).
    /// Whether the name changed.
    pub(super) fn rename_device(
        &mut self,
        device_id: &str,
        name: &str,
    ) -> Result<bool, DeviceRefusal> {
        let name = crate::device_command::device_name(name).ok_or_else(|| {
            DeviceRefusal::new(
                "device.name_invalid",
                "A device's name is one line of 1 to 64 bytes",
            )
        })?;
        let registration = self
            .snapshot
            .ui_state
            .device_registrations
            .iter_mut()
            .find(|registration| registration.id == device_id)
            .ok_or_else(|| {
                DeviceRefusal::new(
                    "device.unknown",
                    format!("Device {device_id} is not registered"),
                )
            })?;
        if registration.origin.peer_key().is_some() {
            return Err(DeviceRefusal::new(
                "device.paired",
                format!("Device {device_id} is a paired machine, named by its pairing"),
            ));
        }
        if registration.label == name {
            return Ok(false);
        }
        registration.label = name.to_owned();
        self.rebuild_device_rows();
        self.persist_current_ui_state();
        Ok(true)
    }

    /// Whom `hide device leftover` asks, for a caller on `caller_device`:
    /// the node of the connected device `named`, or of the core's own
    /// machine. A paired machine runs its own Hide, whose kit there is its
    /// own to change.
    pub(crate) fn device_leftover_ask(
        &self,
        caller_device: &str,
        named: Option<&str>,
        remove: bool,
    ) -> Result<crate::core_calls::DeviceLeftoverAsk, String> {
        if caller_device != self.node.as_str() {
            return Err("machine_not_permitted".into());
        }
        let device = match named {
            Some(name) => self.machine_named(name)?,
            None => self.node.to_string(),
        };
        if device == self.node.as_str() {
            return Ok(crate::core_calls::DeviceLeftoverAsk {
                node: self.own_node(),
                device,
                cli_dir: crate::kit::LOCAL_CLI_DIR.to_owned(),
                remove,
            });
        }
        let registration = self.device_registration(&device).ok_or("device_unknown")?;
        if registration.origin.keeps_own_settings() {
            return Err("device_keeps_its_own".into());
        }
        let cli_dir = self.device_cli_dir(registration);
        let (_, node) = self
            .linked_node(&device)
            .map_err(|_| "machine_unavailable")?;
        Ok(crate::core_calls::DeviceLeftoverAsk {
            node,
            device,
            cli_dir,
            remove,
        })
    }

    /// `hide device` from a caller on `caller_device`: the answer, and
    /// whether the snapshot changed. Only the core's own machine may ask,
    /// as only it may start agents on another machine.
    pub(crate) fn device_command(
        &mut self,
        caller_device: &str,
        command: crate::device_command::DeviceCommand,
    ) -> Result<(serde_json::Value, bool), String> {
        use crate::device_command::DeviceCommand;
        if caller_device != self.node.as_str() {
            return Err("machine_not_permitted".into());
        }
        let refused = |refusal: DeviceRefusal| refusal.code.replace('.', "_");
        match command {
            DeviceCommand::List => {
                let devices = self
                    .snapshot
                    .navigator
                    .devices
                    .iter()
                    .filter(|device| device.kind == "remote")
                    .map(|device| self.device_answer(device))
                    .collect::<Vec<_>>();
                let peers = self
                    .snapshot
                    .navigator
                    .peers
                    .iter()
                    .map(crate::peer_machines::answer)
                    .collect::<Vec<_>>();
                let guest_panes = self
                    .snapshot
                    .navigator
                    .guest_panes
                    .iter()
                    .map(crate::guest_panes::answer)
                    .collect::<Vec<_>>();
                Ok((
                    serde_json::json!({
                        "devices": devices,
                        "peers": peers,
                        "guest_panes": guest_panes,
                    }),
                    false,
                ))
            }
            DeviceCommand::Add {
                ssh_alias,
                name,
                host_consent,
            } => {
                let ssh_alias = ssh_alias.trim().to_owned();
                let payload = super::events::RegisterDevicePayload {
                    label: name.unwrap_or_else(|| ssh_alias.clone()),
                    ssh_alias,
                    host_consent,
                    wsl_distro: None,
                };
                let id = self.register_device(payload).map_err(refused)?;
                let device = self
                    .snapshot
                    .navigator
                    .devices
                    .iter()
                    .find(|device| device.id == id)
                    .map(|device| self.device_answer(device))
                    .ok_or("device_unavailable")?;
                let name = device["label"].as_str().unwrap_or(&id).to_owned();
                // A device added with the consent installs its helper now.
                let next_action = (!host_consent).then(|| format!(
                    "Ask the operator to open Settings > Devices in Hide and choose Allow and install on {name}'s row. Until then Hide installs nothing there, and the device's files, Git and terminal input wait for it."
                ));
                Ok((
                    serde_json::json!({
                        "device": device,
                        "next_action": next_action,
                    }),
                    true,
                ))
            }
            DeviceCommand::Remove { device_id } => {
                let device_id = self.machine_named(&device_id)?;
                // A file tab's unsaved draft lives in the shell, which
                // Settings' Remove asks to store first; this command cannot.
                if self.snapshot.editor.tabs.iter().any(|tab| {
                    crate::address::device_of(&tab.checkout_id) == Some(device_id.as_str())
                }) {
                    return Err("device_files_open".into());
                }
                self.remove_device(&device_id).map_err(refused)?;
                Ok((serde_json::json!({ "device_id": device_id }), true))
            }
            DeviceCommand::Rename { device_id, name } => {
                let device_id = self.machine_named(&device_id)?;
                let changed = self.rename_device(&device_id, &name).map_err(refused)?;
                Ok((
                    serde_json::json!({ "device_id": device_id, "name": name.trim() }),
                    changed,
                ))
            }
            // Asked of the machine off this lock (`Self::device_leftover_ask`).
            DeviceCommand::Leftover { .. } => Err("device_unavailable".into()),
            DeviceCommand::Retry { device_id } => {
                let device_id = self.machine_named(&device_id)?;
                let registration = self
                    .device_registration(&device_id)
                    .ok_or("device_unknown")?;
                if !registration.origin.core_redials() {
                    return Err("device_dials_in".into());
                }
                // A connected device, an attempt that runs and one waiting
                // on the operator are left as they are, as the row offers no
                // Retry for them: asking again converges on the same
                // attempt, and an agent never ends a question the operator
                // is answering (B30).
                let state = |runtime: &Self| {
                    runtime
                        .snapshot
                        .navigator
                        .devices
                        .iter()
                        .find(|device| device.id == device_id)
                        .map(|device| runtime.device_answer(device))
                        .ok_or("device_unavailable")
                };
                let before = state(self)?;
                let started = before["state"] == "failed";
                if started {
                    self.retry_remote_device(&device_id);
                }
                let answer = crate::device_command::Retried {
                    started,
                    device: state(self)?
                        .as_object()
                        .cloned()
                        .ok_or("device_unavailable")?,
                };
                Ok((
                    serde_json::to_value(answer).map_err(|_| "device_unavailable")?,
                    started,
                ))
            }
        }
    }

    /// One device as `hide device` answers it.
    fn device_answer(&self, device: &crate::model::DeviceSnapshot) -> serde_json::Value {
        let remote_state = self
            .snapshot
            .status
            .remote
            .iter()
            .find(|status| status.target_id == device.id)
            .map(|status| status.state.as_str());
        let host = self.device_hosts.get(&device.id);
        crate::device_command::device_answer(
            device,
            remote_state,
            host.and_then(|host| host.problem),
            host.and_then(|host| host.start_refused),
        )
    }
}

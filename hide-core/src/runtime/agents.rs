use super::*;
use crate::recover::{Resident, lock};

/// The agents phones may have open at once: hided serves at most four phones
/// with two sockets each, so a longer list is not one hided sends.
const MAX_PHONE_VIEWED_PANES: usize = 16;

/// The panes the operator looks at, per machine, as the read axis reads them
/// (`Runtime::looked_at`): this machine's focus pane as the operator chose
/// it while this machine is in front, each device's own focus while that
/// device is in front and its window shows the pane's tab
/// (`remote_read_focus`), both only while the screen
/// they were chosen on shows (`LookInputs::chosen_shows`: this machine's own
/// while a window of it shows it, another machine's view while that machine
/// shows it), and every agent a phone has
/// open. One value, so a move of any of its parts is one comparison
/// (`Runtime::follow_operator_look`).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct OperatorLook {
    local: Vec<String>,
    devices: BTreeMap<String, Vec<String>>,
    /// The Hide Bot threads looked at (`LookInputs::looked_threads`).
    threads: BTreeSet<u64>,
}

impl OperatorLook {
    /// Whether it holds `pane`, on this machine or a device.
    pub(super) fn holds(&self, pane: &str) -> bool {
        let devices = self.devices.values().flatten();
        self.local.iter().chain(devices).any(|one| one == pane)
    }
}

/// Which of this machine's panes the lineage pass saw, and how each one's
/// connection stood, so a Reopen's published state ends with the need for it.
#[derive(Default)]
struct ReopenScope {
    panes: HashSet<String>,
    connected: HashSet<String>,
    not_connected: HashSet<String>,
}

impl Runtime {
    pub(super) fn advance_remote_file_generation(&mut self) -> u64 {
        self.next_remote_file_generation = self.next_remote_file_generation.saturating_add(1);
        self.next_remote_file_generation
    }

    pub(super) fn mark_remote_files_unavailable(
        &mut self,
        status_index: usize,
        root_path: String,
        message: String,
        generation: u64,
    ) {
        self.snapshot.status.remote[status_index].files = RemoteFileListSnapshot {
            root_path: Some(root_path),
            state: "unavailable".to_owned(),
            entries: Vec::new(),
            message: Some(message),
            generation,
        };
    }

    /// Lists the device's file panel root again once its helper is ready, when
    /// the last listing could not run for want of it.
    pub(super) fn relist_remote_files(&mut self, target_id: &str) {
        let Some(root_path) = self
            .snapshot
            .status
            .remote
            .iter()
            .find(|status| status.target_id == target_id)
            .filter(|status| matches!(status.files.state.as_str(), "unavailable" | "not_allowed"))
            .and_then(|status| status.files.root_path.clone())
        else {
            return;
        };
        self.request_remote_file_list(RemoteFileListPayload {
            target_id: target_id.to_owned(),
            root_path,
        });
    }

    pub(super) fn request_remote_file_list(&mut self, payload: RemoteFileListPayload) -> bool {
        let target_id = payload.target_id;
        let root_path = payload.root_path;
        let Some(status_index) = self
            .snapshot
            .status
            .remote
            .iter()
            .position(|status| status.target_id == target_id)
        else {
            self.set_error(
                "remote.files.unknown_target",
                format!("Remote file listing requested an unconfigured target {target_id}"),
                false,
            );
            return true;
        };
        if !hide_platform::path::is_wire_absolute(&root_path)
            || root_path.bytes().any(|byte| byte.is_ascii_control())
        {
            let generation = self.advance_remote_file_generation();
            self.mark_remote_files_unavailable(
                status_index,
                root_path.clone(),
                "Remote file root must be an absolute single-line path".to_owned(),
                generation,
            );
            self.set_error(
                "remote.files.invalid_root",
                format!("Remote file root is invalid for target {target_id}"),
                false,
            );
            return true;
        }
        let status = &self.snapshot.status.remote[status_index];
        if status.state != "connected" {
            let message = status
                .message
                .clone()
                .unwrap_or_else(|| format!("Remote target {target_id} is not connected"));
            let generation = self.advance_remote_file_generation();
            self.mark_remote_files_unavailable(status_index, root_path, message, generation);
            return true;
        }
        let root_is_authoritative = status.session.as_ref().is_some_and(|session| {
            session
                .workspaces
                .iter()
                .flat_map(|workspace| workspace.checkouts.iter())
                .any(|checkout| checkout.path == root_path)
        });
        if !root_is_authoritative {
            let generation = self.advance_remote_file_generation();
            self.mark_remote_files_unavailable(
                status_index,
                root_path.clone(),
                "Remote file root is not part of the authoritative engine session".to_owned(),
                generation,
            );
            self.set_error(
                "remote.files.unknown_root",
                format!("Remote file root {root_path} is not open on target {target_id}"),
                false,
            );
            return true;
        }
        if status.files.root_path.as_deref() == Some(root_path.as_str())
            && matches!(status.files.state.as_str(), "loading" | "ready")
        {
            return false;
        }
        // The device's helper lists it, as it lists the web Explorer's
        // folders: the same confinement to the checkout's opened root on
        // either shell (PRD S5.5 D-05). A device without a ready helper
        // lists nothing and says why.
        let channel = match self.node_link(&target_id) {
            Ok(channel) => channel,
            Err(message) => {
                let generation = self.advance_remote_file_generation();
                self.mark_remote_files_unavailable(status_index, root_path, message, generation);
                // A device without consent says what allowing it installs
                // and runs, so the shell can ask for it where the files are
                // (PRD S5.5 B50).
                let host = self.host_snapshot(&target_id);
                if host.state == crate::model::DeviceHostState::NotAllowed {
                    let helper_root = host.helper_root.unwrap_or_else(|| self.host_helper_root());
                    let cli_dir = host.cli_dir.unwrap_or_default();
                    let files = &mut self.snapshot.status.remote[status_index].files;
                    files.state = "not_allowed".to_owned();
                    files.message = Some(format!(
                        "Hide reads this device's files through a small helper it installs at {helper_root} and runs only while Hide is connected over SSH, with the hide command beside it linked in {cli_dir}. Allowing it lets Hide read and change files and Git in this device's checkouts and lets its panes open files and pages in Hide; later updates within the same scope install without asking again."
                    ));
                }
                return true;
            }
        };
        let Some(context) = self.worker_context.clone() else {
            let message = "The remote file worker is unavailable".to_owned();
            let generation = self.advance_remote_file_generation();
            self.mark_remote_files_unavailable(
                status_index,
                root_path,
                message.clone(),
                generation,
            );
            self.set_error("remote.files.worker_unavailable", message, true);
            return true;
        };

        let generation = self.advance_remote_file_generation();
        self.snapshot.status.remote[status_index].files = RemoteFileListSnapshot {
            root_path: Some(root_path.clone()),
            state: "loading".to_owned(),
            entries: Vec::new(),
            message: None,
            generation,
        };
        self.push_diagnostic(
            "remote.files.requested",
            format!("Listing remote files for {target_id} at {root_path}"),
        );
        let worker_target_id = target_id.clone();
        let worker_root_path = root_path.clone();
        match thread::Builder::new()
            .name(format!("hide-core-remote-files-{target_id}"))
            .spawn(move || {
                let result =
                    crate::node_access::list_folder(channel.as_ref(), &worker_root_path, "")
                        .map_err(|error| error.to_string());
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                let changed = lock(&runtime).ingest_remote_file_list_result(
                    &worker_target_id,
                    &worker_root_path,
                    generation,
                    result,
                );
                drop(runtime);
                if changed {
                    context.notifier.notify();
                }
            }) {
            Ok(_) => true,
            Err(error) => self.ingest_remote_file_list_result(
                &target_id,
                &root_path,
                generation,
                Err(format!("Remote file worker could not be started: {error}")),
            ),
        }
    }

    pub(super) fn ingest_remote_file_list_result(
        &mut self,
        target_id: &str,
        root_path: &str,
        generation: u64,
        result: Result<hide_node_link::list::Listing, String>,
    ) -> bool {
        let Some(status_index) = self
            .snapshot
            .status
            .remote
            .iter()
            .position(|status| status.target_id == target_id)
        else {
            self.set_error(
                "remote.files.unknown_target",
                format!("Remote file result named an unconfigured target {target_id}"),
                false,
            );
            return true;
        };
        let files = &self.snapshot.status.remote[status_index].files;
        if files.generation != generation || files.root_path.as_deref() != Some(root_path) {
            self.push_diagnostic(
                "remote.files.stale",
                format!(
                    "Ignored stale remote file result for {target_id} at {root_path} generation {generation}"
                ),
            );
            return true;
        }
        match result {
            Ok(listing) => {
                // The helper's order: folders first, then the natural name
                // order the Explorer uses.
                let base = root_path.trim_end_matches('/');
                let entries = listing.entries;
                let entry_count = entries.len();
                self.snapshot.status.remote[status_index].files = RemoteFileListSnapshot {
                    root_path: Some(root_path.to_owned()),
                    state: "ready".to_owned(),
                    entries: entries
                        .into_iter()
                        .map(|entry| RemoteFileEntrySnapshot {
                            path: format!("{base}/{}", entry.name),
                            name: entry.name,
                            is_directory: entry.is_directory,
                        })
                        .collect(),
                    message: None,
                    generation,
                };
                self.push_diagnostic(
                    "remote.files.ready",
                    format!("Listed {entry_count} remote files for {target_id} at {root_path}"),
                );
            }
            Err(message) => {
                self.mark_remote_files_unavailable(
                    status_index,
                    root_path.to_owned(),
                    message.clone(),
                    generation,
                );
                crate::diagnostic!(serde_json::json!({
                    "component": "remote_files",
                    "kind": "remote.files_failed",
                    "target": target_id,
                    "root_path": root_path,
                    "generation": generation,
                    "message": message,
                }));
            }
        }
        true
    }

    pub(super) fn request_remote_control(&mut self, payload: RemoteControlPayload) -> bool {
        self.request_remote_control_inner(payload, false, FailureReport::Notice);
        true
    }

    pub(super) fn request_remote_terminal(&mut self, payload: RemoteControlPayload) -> bool {
        self.send_remote_terminal(payload, FailureReport::Notice);
        true
    }

    /// Asks for a terminal tab on a device and says whether the request went
    /// to it; a refusal before that is reported as `report` says.
    pub(super) fn send_remote_terminal(
        &mut self,
        payload: RemoteControlPayload,
        report: FailureReport,
    ) -> bool {
        self.request_remote_control_inner(payload, true, report)
    }

    /// Whether the request was handed to the device's worker.
    fn request_remote_control_inner(
        &mut self,
        payload: RemoteControlPayload,
        terminal_intent: bool,
        report: FailureReport,
    ) -> bool {
        // The operator choosing a device's pane moves its tab's pair view as
        // choosing one of this machine does (B25, `follow_pair_focus`).
        let focused = match &payload.request {
            RemoteControlRequest::FocusPane { pane_id } => Some(pane_id.clone()),
            _ => None,
        };
        let (changed, read) = self.change_look(|runtime| {
            runtime.request_remote_control_inner_steps(payload, terminal_intent, report)
        });
        if changed && let Some(pane) = focused {
            self.follow_pair_focus(&pane);
        }
        changed || read
    }

    /// The steps of `request_remote_control_inner`, which runs them as one selection (`look.rs`).
    fn request_remote_control_inner_steps(
        &mut self,
        payload: RemoteControlPayload,
        terminal_intent: bool,
        report: FailureReport,
    ) -> bool {
        let selects = chooses_on_device(&payload.request);
        let target_id = payload.target_id;
        let request_id = payload.request_id;
        let focus_device = payload.focus_device;
        let pane_focus_target = match (&payload.request, payload.report_pane_focus_outcome) {
            (RemoteControlRequest::FocusPane { pane_id }, true) => Some(pane_id.clone()),
            _ => None,
        };
        macro_rules! fail_request {
            ($kind:expr, $message:expr, $retryable:expr $(,)?) => {{
                let message = $message;
                if pane_focus_target.is_some() {
                    self.finish_pane_focus_request_by_id(
                        &request_id,
                        "failed",
                        Some(message.clone()),
                        $retryable,
                    );
                }
                self.report_remote_failure(report, &target_id, $kind, message, $retryable);
                return false;
            }};
        }
        if target_id.trim().is_empty() || request_id.trim().is_empty() {
            fail_request!(
                "remote.control.invalid_request",
                "Remote control requires non-empty target_id and request_id".to_owned(),
                false,
            );
        }
        if self
            .remote_control_requests
            .iter()
            .any(|known| known == &(target_id.clone(), request_id.clone()))
        {
            self.push_diagnostic(
                "remote.control.duplicate_ignored",
                format!("Ignored duplicate remote request {request_id} for {target_id}"),
            );
            return false;
        }
        if let Some(pane_id) = pane_focus_target.as_deref() {
            self.snapshot.status.pane_focus_request = Some(PaneFocusRequestSnapshot {
                request_id: request_id.clone(),
                target_pane_id: pane_id.to_owned(),
                phase: "pending".to_owned(),
                message: None,
                retryable: false,
            });
        }
        // Checkout navigation is core UI state. In particular an empty
        // checkout or draft must never turn into OpenOwner and start a PTY.
        if self.separate_view_areas()
            && let RemoteControlRequest::FocusWorkspace {
                workspace_id,
                checkout_id,
            } = &payload.request
        {
            let key = self
                .catalog_workspaces()
                .find(|workspace| workspace.device_id == target_id && workspace.id == *workspace_id)
                .and_then(|workspace| {
                    workspace
                        .checkouts
                        .iter()
                        .find(|checkout| checkout_id.as_ref().is_none_or(|id| id == &checkout.id))
                })
                .map(|checkout| (target_id.clone(), checkout.path.clone()));
            let Some(key) = key else {
                fail_request!(
                    "remote.control.workspace_not_found",
                    "This checkout is no longer available. Select it again.".to_owned(),
                    false
                );
            };
            self.reconcile_node_agent_topology(&target_id);
            let live = self
                .workspace_views
                .as_ref()
                .and_then(|store| store.views.get(&key.0, &key.1))
                .and_then(|view| {
                    view.selected_agent_layout()
                        .active()
                        .filter(|id| !view.agent_groups.drafts.contains(*id))
                        .map(str::to_owned)
                });
            self.show_agent_workspace_tab(&key, live);
            self.remember_core_workspace_choice(&target_id, &request_id, key);
            self.supersede_start_navigation();
            if self.remote_control_requests.len() == 128 {
                self.remote_control_requests.pop_front();
            }
            self.remote_control_requests
                .push_back((target_id, request_id));
            return false;
        }
        let Some(context) = self.remote_controls.get(&target_id).cloned() else {
            fail_request!(
                "remote.control.unavailable",
                format!("Remote control is unavailable for target {target_id}"),
                true,
            );
        };
        let Some(remote) = self
            .snapshot
            .status
            .remote
            .iter()
            .find(|remote| remote.target_id == target_id)
        else {
            fail_request!(
                "remote.control.unknown_target",
                format!("Remote target {target_id} is not configured"),
                false,
            );
        };
        if remote.state != "connected" {
            fail_request!(
                "remote.control.not_connected",
                format!(
                    "Remote target {target_id} is {}; no command was sent",
                    remote.state
                ),
                true,
            );
        }
        let Some(session) = remote.session.clone() else {
            fail_request!(
                "remote.control.session_missing",
                format!("Remote target {target_id} has no authoritative session projection"),
                true,
            );
        };
        let connection_generation = *self
            .remote_connection_generations
            .entry(target_id.clone())
            .or_insert(0);
        let remote_mutation = remote_mutation_descriptor(&session, &payload.request);
        let mut source_pane_id = None;
        if let Some(pane_id) = payload.request.pane_id().map(str::to_owned) {
            if pane_id.trim().is_empty() {
                fail_request!(
                    "remote.control.invalid_pane",
                    "Remote pane control requires a non-empty pane_id".to_owned(),
                    false,
                );
            }
            let pane_exists = session.workspaces.iter().any(|workspace| {
                workspace.checkouts.iter().any(|checkout| {
                    checkout
                        .tabs
                        .iter()
                        .any(|tab| tab.panes.iter().any(|pane| pane.id == pane_id))
                })
            });
            if !pane_exists {
                fail_request!(
                    "remote.control.pane_not_found",
                    format!("Pane {pane_id} does not belong to remote target {target_id}"),
                    false,
                );
            }
            source_pane_id = crate::address::pane_of(&pane_id, &target_id).map(str::to_owned);
            if source_pane_id.is_none() {
                fail_request!(
                    "remote.control.invalid_pane_scope",
                    format!("Pane {pane_id} is not scoped to remote target {target_id}"),
                    false,
                );
            }
            // A device pane's split right is judged by the pane floor once, at
            // the request, on the rectangles its device reports: the device's
            // tab takes one mutation at a time, refused below while busy.
            if let RemoteControlRequest::SplitPane {
                direction: crate::live::PaneSplitDirection::Right,
                ..
            } = &payload.request
                && let Err(refusal) = self.split_right_floor(&pane_id)
            {
                fail_request!(refusal.event_code(), refusal.message().to_owned(), false);
            }
            let status_unknown = matches!(&payload.request, RemoteControlRequest::ClosePane { .. })
                && session
                    .agents
                    .iter()
                    .any(|agent| agent.pane_id == pane_id && agent.requires_close_status_check);
            if status_unknown {
                self.report_remote_failure(report, &target_id,
                    "remote.control.close_status_unknown",
                    format!(
                        "Pane {pane_id} on {target_id} has an unknown activity status; refresh status before closing"
                    ),
                    true,
                );
                return false;
            }
            let needs_confirmation =
                matches!(&payload.request, RemoteControlRequest::ClosePane { .. })
                    && session
                        .agents
                        .iter()
                        .any(|agent| agent.pane_id == pane_id && agent.requires_close_confirmation);
            if needs_confirmation && !payload.request.confirmed() {
                self.report_remote_failure(report, &target_id,
                    "remote.control.close_confirmation_required",
                    format!(
                        "Pane {pane_id} on {target_id} is working or needs attention; remote close requires confirmed=true"
                    ),
                    false,
                );
                return false;
            }
            if matches!(
                &payload.request,
                RemoteControlRequest::TogglePaneZoom { .. }
            ) && remote_pane_alone_unzoomed(&session, &pane_id)
            {
                self.push_diagnostic(
                    "remote.control.zoom_single_pane",
                    format!(
                        "Pane {pane_id} on {target_id} is its tab's only pane; zoom was not sent"
                    ),
                );
                return false;
            }
        }

        // The Workspace that holds the agent or tab the request chooses,
        // which is in front only once the device's engine has moved there.
        let agent_workspace_key = self
            .separate_view_areas()
            .then(|| self.remote_request_workspace_key(&target_id, &session, &payload.request))
            .flatten();
        // The Workspace this request chooses, remembered once the device's
        // front lands there (D-11): a Workspace opened from Main or an
        // Overview names its checkout; an agent or tab, the checkout holding
        // it.
        let chosen_key = match &payload.request {
            RemoteControlRequest::FocusWorkspace {
                workspace_id,
                checkout_id: Some(checkout_id),
            }
            | RemoteControlRequest::CreateTab {
                workspace_id,
                checkout_id: Some(checkout_id),
                ..
            } if self.separate_view_areas() => self.workspace_key(workspace_id, checkout_id),
            _ => agent_workspace_key,
        };
        let focused_tab = session
            .workspaces
            .iter()
            .flat_map(|workspace| &workspace.checkouts)
            .flat_map(|checkout| &checkout.tabs)
            .find(|tab| match &payload.request {
                RemoteControlRequest::FocusTab { tab_id } => tab.id.as_ref() == Some(tab_id),
                RemoteControlRequest::FocusPane { pane_id } => {
                    tab.panes.iter().any(|pane| &pane.id == pane_id)
                }
                _ => false,
            })
            .and_then(|tab| tab.id.clone().map(|id| (id, tab.delegated)));
        if let Some(key) = chosen_key.as_ref()
            && let Some((tab, _)) = focused_tab.as_ref()
            && self.agent_tab_waiting_in(key, tab)
        {
            fail_request!(
                "agent_layout.display_limit",
                "This tab is waiting for an Agent area slot. Close a tab before selecting it."
                    .to_owned(),
                false
            );
        }
        let mut action = match payload.request {
            RemoteControlRequest::FocusPane { .. } => {
                RemoteControlAction::Pane(PaneControlAction::Focus {
                    pane_id: source_pane_id.expect("remote pane source id was validated"),
                })
            }
            RemoteControlRequest::SplitPane { direction, cwd, .. } => {
                RemoteControlAction::Pane(PaneControlAction::Split {
                    pane_id: source_pane_id.expect("remote pane source id was validated"),
                    direction,
                    cwd,
                })
            }
            RemoteControlRequest::TogglePaneZoom { .. } => {
                RemoteControlAction::Pane(PaneControlAction::ToggleZoom {
                    pane_id: source_pane_id.expect("remote pane source id was validated"),
                })
            }
            RemoteControlRequest::ClosePane { .. } => {
                RemoteControlAction::Pane(PaneControlAction::Close {
                    pane_id: source_pane_id.expect("remote pane source id was validated"),
                })
            }
            RemoteControlRequest::FocusWorkspace {
                workspace_id,
                checkout_id,
            } => {
                let Some((project, checkout)) =
                    remote_checkout(&session, &workspace_id, checkout_id.as_deref())
                else {
                    self.report_remote_failure(
                        report,
                        &target_id,
                        "remote.control.workspace_not_found",
                        format!(
                            "Workspace {workspace_id} does not belong to remote target {target_id}"
                        ),
                        false,
                    );
                    return false;
                };
                // Opening a checkout brings its most recent tab forward from
                // whichever engine workspace holds it; only a checkout with no
                // tab opens its owner (D-13).
                let tab = session
                    .active_tab_ids
                    .get(&checkout.id)
                    .or_else(|| checkout.tabs.first().and_then(|tab| tab.id.as_ref()))
                    .and_then(|tab| crate::address::tab_of(tab, &target_id));
                match (tab, &checkout.owner_workspace_id) {
                    (Some(tab), _) => RemoteControlAction::FocusTab {
                        tab_id: tab.to_owned(),
                    },
                    (None, Some(owner)) => RemoteControlAction::FocusWorkspace {
                        workspace_id: owner.clone(),
                    },
                    (None, None) if checkout.unconfirmed => {
                        self.refuse_unconfirmed_owner(report, &target_id, checkout);
                        return false;
                    }
                    (None, None) => RemoteControlAction::OpenOwner {
                        owner: super::projects::owner_open(
                            project, checkout, &target_id, &self.node,
                        ),
                        cwd: checkout.path.clone(),
                        label: checkout.next_tab_label.clone(),
                        area_id: None,
                        group_id: None,
                        admission_id: None,
                    },
                }
            }
            RemoteControlRequest::FocusTab { tab_id } => {
                let exists = !tab_id.trim().is_empty()
                    && session.workspaces.iter().any(|workspace| {
                        workspace.checkouts.iter().any(|checkout| {
                            checkout
                                .tabs
                                .iter()
                                .any(|tab| tab.id.as_deref() == Some(tab_id.as_str()))
                        })
                    });
                if !exists {
                    self.report_remote_failure(
                        report,
                        &target_id,
                        "remote.control.tab_not_found",
                        format!("Tab {tab_id} does not belong to remote target {target_id}"),
                        false,
                    );
                    return false;
                }
                let Some(source_id) = crate::address::tab_of(&tab_id, &target_id) else {
                    self.report_remote_failure(
                        report,
                        &target_id,
                        "remote.control.invalid_tab_scope",
                        format!("Tab {tab_id} is not scoped to remote target {target_id}"),
                        false,
                    );
                    return false;
                };
                RemoteControlAction::FocusTab {
                    tab_id: source_id.to_owned(),
                }
            }
            RemoteControlRequest::CreateTab {
                workspace_id,
                checkout_id,
                cwd,
                label,
                area_id,
            } => {
                let Some((project, checkout)) =
                    remote_checkout(&session, &workspace_id, checkout_id.as_deref())
                else {
                    self.report_remote_failure(
                        report,
                        &target_id,
                        "remote.control.workspace_not_found",
                        format!(
                            "Workspace {workspace_id} does not belong to remote target {target_id}"
                        ),
                        false,
                    );
                    return false;
                };
                if cwd.trim().is_empty() || label.trim().is_empty() {
                    self.report_remote_failure(
                        report,
                        &target_id,
                        "remote.control.invalid_tab",
                        "Remote tab creation requires non-empty cwd and label",
                        false,
                    );
                    return false;
                }
                let key = (target_id.clone(), checkout.path.clone());
                let area_id = area_id.or_else(|| {
                    self.agent_layout_of(&key)
                        .map(|layout| layout.tree.active_area.clone())
                });
                if area_id.as_ref().is_some_and(|id| {
                    self.agent_layout_of(&key)
                        .is_none_or(|layout| layout.tree.area(id).is_none())
                }) {
                    self.report_remote_failure(
                        report,
                        &target_id,
                        "agent_layout.unknown_area",
                        "The Agent area is no longer available",
                        false,
                    );
                    return false;
                }
                let group_id = self
                    .workspace_views
                    .as_ref()
                    .and_then(|store| store.views.get(&key.0, &key.1))
                    .and_then(|view| view.agent_groups.selected.clone())
                    .map(String::into_boxed_str);
                // A new tab goes to the checkout's owner on the device, opened
                // first when none is (D-07, D-10).
                if checkout.owner_workspace_id.is_none() && checkout.unconfirmed {
                    self.refuse_unconfirmed_owner(report, &target_id, checkout);
                    return false;
                }
                match super::projects::tab_host(project, checkout, &target_id, &self.node) {
                    TabHost::Workspace(owner) => RemoteControlAction::CreateTab {
                        workspace_id: owner,
                        cwd,
                        label,
                        area_id,
                        group_id,
                        admission_id: None,
                    },
                    TabHost::Open(owner) => RemoteControlAction::OpenOwner {
                        cwd: owner.path().to_owned(),
                        owner,
                        label,
                        area_id,
                        group_id,
                        admission_id: None,
                    },
                }
            }
            RemoteControlRequest::CloseTab { tab_id, confirmed } => {
                let tab = session
                    .workspaces
                    .iter()
                    .flat_map(|workspace| workspace.checkouts.iter())
                    .flat_map(|checkout| checkout.tabs.iter())
                    .find(|tab| tab.id.as_deref() == Some(tab_id.as_str()));
                let Some(tab) = tab else {
                    self.report_remote_failure(
                        report,
                        &target_id,
                        "remote.control.tab_not_found",
                        format!("Tab {tab_id} does not belong to remote target {target_id}"),
                        false,
                    );
                    return false;
                };
                let pane_ids = tab
                    .panes
                    .iter()
                    .map(|pane| pane.id.as_str())
                    .collect::<HashSet<_>>();
                let status_unknown = session.agents.iter().any(|agent| {
                    pane_ids.contains(agent.pane_id.as_str()) && agent.requires_close_status_check
                });
                if status_unknown {
                    self.report_remote_failure(report, &target_id,
                        "remote.control.close_status_unknown",
                        format!(
                            "Tab {tab_id} on {target_id} has a pane whose activity status is unknown; refresh status before closing"
                        ),
                        true,
                    );
                    return false;
                }
                let needs_confirmation = session.agents.iter().any(|agent| {
                    pane_ids.contains(agent.pane_id.as_str()) && agent.requires_close_confirmation
                });
                if needs_confirmation && !confirmed {
                    self.report_remote_failure(report, &target_id,
                        "remote.control.close_confirmation_required",
                        format!(
                            "Tab {tab_id} on {target_id} contains an agent that is working or needs attention; remote close requires confirmed=true"
                        ),
                        false,
                    );
                    return false;
                }
                let Some(source_id) = crate::address::tab_of(&tab_id, &target_id) else {
                    self.report_remote_failure(
                        report,
                        &target_id,
                        "remote.control.invalid_tab_scope",
                        format!("Tab {tab_id} is not scoped to remote target {target_id}"),
                        false,
                    );
                    return false;
                };
                RemoteControlAction::CloseTab {
                    tab_id: source_id.to_owned(),
                }
            }
        };

        let creation_admission = if terminal_intent {
            match &mut action {
                RemoteControlAction::CreateTab {
                    cwd, admission_id, ..
                }
                | RemoteControlAction::OpenOwner {
                    cwd, admission_id, ..
                } => {
                    let key = (target_id.clone(), cwd.clone());
                    let id = match self.try_reserve_agent_creation(&key) {
                        Ok(id) => id,
                        Err((kind, message)) => {
                            self.report_remote_failure(report, &target_id, kind, message, false);
                            return false;
                        }
                    };
                    *admission_id = Some(id);
                    Some((key, id))
                }
                _ => None,
            }
        } else {
            None
        };
        let chooses_focus = matches!(
            action,
            RemoteControlAction::Pane(PaneControlAction::Focus { .. })
                | RemoteControlAction::FocusTab { .. }
                | RemoteControlAction::FocusWorkspace { .. }
        );
        // A terminal tab chosen on the device's strip takes the surface from
        // a device file the editor shows, as a local tab does (`focus_tab`).
        if matches!(
            action,
            RemoteControlAction::FocusTab { .. }
                | RemoteControlAction::CreateTab { .. }
                | RemoteControlAction::FocusWorkspace { .. }
        ) && self.active_editor_tab_on_device(&target_id)
        {
            self.yield_surface_to_terminal();
        }
        let creation_key = remote_tab_creation_key(&target_id, &action);
        if let Some(key) = creation_key.as_ref()
            && !self.remote_tab_creations_in_flight.insert(key.clone())
        {
            self.push_diagnostic(
                "remote.control.duplicate_tab_ignored",
                format!(
                    "Ignored duplicate in-flight tab.create for workspace {} on {target_id}",
                    key.1
                ),
            );
            return false;
        }
        let remote_operation_key = if let Some(descriptor) = remote_mutation {
            self.remote_operations.retain(|_, operation| {
                !(operation.scope_id == descriptor.scope_id
                    && matches!(operation.phase.as_str(), "failed" | "refused"))
            });
            if self.geometry_tab_busy(&descriptor.scope_id)
                || self.remote_operations.values().any(|operation| {
                    operation.scope_id == descriptor.scope_id
                        && matches!(
                            operation.phase.as_str(),
                            "transmitting" | "awaiting_topology" | "unknown"
                        )
                })
            {
                fail_request!(
                    "remote.control.in_progress",
                    format!(
                        "{} is already running for {} on remote target {}",
                        descriptor.kind, descriptor.scope_id, target_id
                    ),
                    false,
                );
            }
            let operation_key = (target_id.clone(), request_id.clone());
            self.insert_remote_operation(
                &operation_key,
                descriptor,
                unix_milliseconds(),
                connection_generation,
            );
            Some(operation_key)
        } else {
            None
        };
        if self.remote_control_requests.len() == 128 {
            self.remote_control_requests.pop_front();
        }
        self.remote_control_requests
            .push_back((target_id.clone(), request_id.clone()));
        self.push_diagnostic(
            "remote.control.requested",
            format!("Sending {} to {target_id}", action.kind()),
        );
        let dispatched_request_id = request_id.clone();
        let failed_terminals = session
            .workspaces
            .iter()
            .flat_map(|workspace| workspace.checkouts.iter())
            .flat_map(|checkout| checkout.tabs.iter())
            .flat_map(|tab| tab.panes.iter().map(move |pane| (tab, pane)))
            .filter_map(|(tab, pane)| {
                let source = crate::address::pane_of(&pane.id, &target_id)?;
                let selected = match &action {
                    RemoteControlAction::Pane(PaneControlAction::Close { pane_id }) => {
                        pane_id == source
                    }
                    RemoteControlAction::CloseTab { tab_id } => {
                        tab.id
                            .as_deref()
                            .and_then(|id| crate::address::tab_of(id, &target_id))
                            == Some(tab_id.as_str())
                    }
                    _ => false,
                };
                selected
                    .then(|| {
                        pane.failed_terminal_id
                            .as_ref()
                            .map(|id| (source.to_owned(), id.clone()))
                    })
                    .flatten()
            })
            .collect();
        let scope_pane_ids: Vec<String> = session
            .workspaces
            .iter()
            .flat_map(|workspace| workspace.checkouts.iter())
            .flat_map(|checkout| checkout.tabs.iter())
            .filter(|tab| match &action {
                RemoteControlAction::CloseTab { tab_id } => {
                    tab.id
                        .as_deref()
                        .and_then(|id| crate::address::tab_of(id, &target_id))
                        == Some(tab_id.as_str())
                }
                _ => false,
            })
            .flat_map(|tab| tab.panes.iter())
            .filter_map(|pane| crate::address::pane_of(&pane.id, &target_id).map(str::to_owned))
            .collect();
        let approved_peers = session
            .workspaces
            .iter()
            .flat_map(|workspace| &workspace.checkouts)
            .flat_map(|checkout| &checkout.tabs)
            .flat_map(|tab| &tab.panes)
            .filter(|pane| pane.requires_close_confirmation)
            .filter_map(|pane| {
                let source = crate::address::pane_of(&pane.id, &target_id)?;
                scope_pane_ids.contains(&source.to_owned()).then_some(())?;
                Some(crate::recent_closed::capture::ClosePeer {
                    pane_id: source.to_owned(),
                    terminal_id: pane.terminal_id.clone()?,
                    session: session
                        .agents
                        .iter()
                        .find(|agent| agent.pane_id == pane.id)
                        .and_then(|agent| agent.close_session.clone()),
                })
            })
            .collect();
        // The sessions a device close ends, by the scoped pane ids this core
        // knows them by (PRD session-files D-14).
        let closing_panes: Vec<String> = session
            .workspaces
            .iter()
            .flat_map(|workspace| &workspace.checkouts)
            .flat_map(|checkout| &checkout.tabs)
            .flat_map(|tab| tab.panes.iter().map(move |pane| (tab, pane)))
            .filter(|(tab, pane)| match &action {
                RemoteControlAction::Pane(PaneControlAction::Close { pane_id }) => {
                    crate::address::pane_of(&pane.id, &target_id) == Some(pane_id.as_str())
                }
                RemoteControlAction::CloseTab { tab_id } => {
                    tab.id
                        .as_deref()
                        .and_then(|id| crate::address::tab_of(id, &target_id))
                        == Some(tab_id.as_str())
                }
                _ => false,
            })
            .map(|(_, pane)| pane.id.clone())
            .collect();
        if let Err(message) = live::spawn_remote_control_checked(
            context,
            request_id,
            action,
            connection_generation,
            failed_terminals,
            crate::recent_closed::capture::CloseSafety {
                pane_ids: scope_pane_ids,
                approved_peers,
                deadline: std::time::Instant::now()
                    + std::time::Duration::from_millis(
                        remote_operation_key
                            .as_ref()
                            .and_then(|key| self.remote_operations.get(key))
                            .and_then(|operation| operation.deadline_at_unix_ms)
                            .unwrap_or_else(unix_milliseconds)
                            .saturating_sub(unix_milliseconds()),
                    ),
            },
        ) {
            if let Some(key) = remote_operation_key.as_ref() {
                self.fail_remote_operation_reported(report, key, message.clone(), false);
            }
            if let Some(key) = creation_key {
                self.remote_tab_creations_in_flight.remove(&key);
            }
            if let Some((key, id)) = creation_admission {
                self.finish_agent_creation(&key, id);
            }
            if pane_focus_target.is_some() {
                self.finish_pane_focus_request_by_id(
                    &dispatched_request_id,
                    "failed",
                    Some(message.clone()),
                    true,
                );
            }
            if remote_operation_key.is_none() {
                self.report_remote_failure(
                    report,
                    &target_id,
                    "remote.control.worker_failed",
                    message,
                    true,
                );
            }
            return false;
        }
        if !closing_panes.is_empty() {
            self.expect_device_session_close(&target_id, &dispatched_request_id, closing_panes);
        }
        if chooses_focus {
            self.supersede_start_navigation();
        }
        // A choice on the device in front is the operator's look chosen on
        // this request's screen, though neither the front nor the focus moves
        // here (`docs/status-model.md`, Hide owns the read axis). One that
        // brings the device forward records it below; one on a device behind
        // claims nothing of the look in front.
        if selects && self.device_in_front(&target_id) {
            self.choose_look_screen();
        }
        if let Some(key) = chosen_key {
            if let Some((tab, delegated)) = focused_tab {
                self.reveal_remote_agent_tab(&key, &tab, delegated);
            } else {
                self.choose_when_in_front(&target_id, &dispatched_request_id, key);
                if terminal_intent {
                    self.await_terminal_choice(&target_id, &dispatched_request_id);
                }
            }
        }
        if focus_device && !self.device_in_front(&target_id) {
            self.bring_device_forward(target_id.clone());
        }
        true
    }

    /// The Workspace a device focus request lands on: the checkout holding
    /// the pane or tab it names.
    fn remote_request_workspace_key(
        &self,
        target_id: &str,
        session: &RemoteSessionSnapshot,
        request: &RemoteControlRequest,
    ) -> Option<workspace_view::WorkspaceKey> {
        let holds = |checkout: &CheckoutSnapshot| match request {
            RemoteControlRequest::FocusPane { pane_id } => checkout
                .tabs
                .iter()
                .any(|tab| tab.panes.iter().any(|pane| &pane.id == pane_id)),
            RemoteControlRequest::FocusTab { tab_id } => checkout
                .tabs
                .iter()
                .any(|tab| tab.id.as_deref() == Some(tab_id.as_str())),
            _ => false,
        };
        let (workspace, checkout) = session.workspaces.iter().find_map(|workspace| {
            workspace
                .checkouts
                .iter()
                .find(|checkout| holds(checkout))
                .map(|checkout| (workspace, checkout))
        })?;
        Some(
            self.workspace_key(&workspace.id, &checkout.id)
                .unwrap_or_else(|| (target_id.to_owned(), checkout.path.clone())),
        )
    }

    pub fn ingest_usage(&mut self, usage: Vec<crate::usage::model::AgentUsage>) -> bool {
        let mut changed = false;
        for reading in usage {
            let Some(row) = self.snapshot.usage.nodes[0]
                .agents
                .iter_mut()
                .find(|row| row.agent == reading.agent)
            else {
                continue;
            };
            // Each profile account's reading rides with its agent's (B23).
            if row.limits != reading.limits || row.profiles != reading.profiles {
                row.limits = reading.limits;
                row.profiles = reading.profiles;
                changed = true;
            }
        }
        if !changed {
            return false;
        }
        self.usage_edit += 1;
        if self.snapshot.ui_state.usage.reconcile(&self.snapshot.usage) {
            self.persist_ui_state();
        }
        self.refresh_background_ai();
        // A start gives way to the next account by what is left of its own.
        self.refresh_start_profiles();
        true
    }

    pub(crate) fn usage_activity(&self) -> crate::usage::UsageActivity {
        crate::usage::UsageActivity {
            window_visible: self.usage_window_visible || self.reads_usage_headless(),
            shown: self.usage_window_visible || self.usage_phone_shown,
            popover_open_generation: self.usage_popover_open_generation,
            hidden: self.snapshot.ui_state.usage.hidden.clone(),
            required: if self.memory_reads_usage() || self.limit_reads_usage() {
                self.ai_settings
                    .as_ref()
                    .filter(|settings| settings.enabled && settings.chosen)
                    .map(|settings| {
                        // The usage rows are keyed by the agent's engine name,
                        // which is not the provider id for every agent (agy
                        // runs the `antigravity` provider).
                        settings
                            .router_config()
                            .priority
                            .iter()
                            .filter_map(|item| hide_agent_adapter::adapter(item.provider.agent()))
                            .map(|row| row.engine_kind.to_owned())
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            },
            profiles: self.usage_profiles(),
        }
    }

    /// This machine's profiles of the agents whose limits Hide reads, in the
    /// list's order (PRD agent-profiles B23); none a start may not take
    /// (`ProfileSnapshot::startable`), and none whose account its node
    /// could not resolve.
    fn usage_profiles(&self) -> Vec<crate::usage::UsageProfile> {
        let Some(profiles) = self.machine_profiles(self.node.as_str()) else {
            return Vec::new();
        };
        profiles
            .profiles
            .iter()
            .filter(|profile| profile.startable)
            .filter_map(|profile| {
                let row = hide_agent_adapter::adapter(&profile.kind)?;
                row.usage.limit_sources().next()?;
                Some(crate::usage::UsageProfile {
                    agent: row.engine_kind.to_owned(),
                    id: hide_agent_adapter::ProfileId(profile.id.clone()),
                    account: profile.account_key.clone()?,
                })
            })
            .collect()
    }

    /// Stamps when an agent last worked or waited on the operator, the clock
    /// the usage limit reads (`limit_reads_usage`).
    pub(super) fn note_agent_work(&mut self) {
        let connected = self.snapshot.status.engine.state == "connected";
        if crate::agent_state::any_agent_active(&self.snapshot.navigator.agents, connected) {
            self.agent_worked_at_unix_ms = unix_milliseconds();
        }
    }

    /// Starts the read axis's view of a new connection to one engine:
    /// a mark no earlier connection wrote, and no pane settled yet. Every
    /// connect starts one, because a reconnect cannot tell whether the server
    /// it reaches is the one it lost; the panes' marks say that
    /// (`agent_state::ReadConnection`).
    pub(crate) fn begin_read_connection(&mut self, target_id: Option<&str>) {
        let connection =
            crate::agent_state::ReadConnection::new(super::read_mark(self.read_marks_made));
        self.read_marks_made = self.read_marks_made.saturating_add(1);
        crate::diagnostic!(serde_json::json!({
            "component": "read_state",
            "kind": "connection.started",
            "target": target_id.unwrap_or("local"),
            "mark": connection.mark,
        }));
        match target_id {
            None => self.local_read_connection = connection,
            Some(target_id) => {
                self.remote_read_connections
                    .insert(target_id.to_owned(), connection);
            }
        }
    }

    /// The mark of the connection `device`'s engine is read on now: this
    /// machine's, or a device's once it has connected.
    pub(super) fn read_mark(&self, device: &str) -> Option<String> {
        if device == self.node.as_str() {
            Some(self.local_read_connection.mark.clone())
        } else {
            self.remote_read_connections
                .get(device)
                .map(|connection| connection.mark.clone())
        }
    }

    /// The connection the read axis judges one target's panes on.
    pub(super) fn read_connection(
        &mut self,
        target_id: Option<&str>,
    ) -> &mut crate::agent_state::ReadConnection {
        match target_id {
            None => &mut self.local_read_connection,
            Some(target_id) => {
                if !self.remote_read_connections.contains_key(target_id) {
                    self.begin_read_connection(Some(target_id));
                }
                self.remote_read_connections
                    .get_mut(target_id)
                    .expect("inserted above")
            }
        }
    }

    /// The panes on one target's server that should carry this connection's
    /// mark, by the engine's own pane id: those whose saved read record or
    /// completion names it. The lineage writer writes the ones that do not.
    pub(crate) fn wanted_server_marks(&self, target_id: Option<&str>) -> BTreeMap<String, String> {
        let (connection, agents, device) = match target_id {
            None => (
                &self.local_read_connection,
                self.snapshot.navigator.agents.as_slice(),
                None,
            ),
            Some(target_id) => {
                let Some(connection) = self.remote_read_connections.get(target_id) else {
                    return BTreeMap::new();
                };
                let Some(session) = self
                    .snapshot
                    .status
                    .remote
                    .iter()
                    .find(|remote| remote.target_id == target_id)
                    .and_then(|remote| remote.session.as_ref())
                else {
                    return BTreeMap::new();
                };
                (connection, session.agents.as_slice(), Some(target_id))
            }
        };
        let names = |server: &Option<String>| server.as_deref() == Some(connection.mark.as_str());
        let ui_state = &self.snapshot.ui_state;
        agents
            .iter()
            .filter(|agent| {
                ui_state
                    .pane_read_records
                    .get(&agent.pane_id)
                    .is_some_and(|record| names(&record.server))
                    || ui_state
                        .pane_completions
                        .get(&agent.pane_id)
                        .is_some_and(|completion| names(&completion.server))
            })
            .filter_map(|agent| {
                let pane_id = match device {
                    None => agent.pane_id.as_str(),
                    Some(device) => crate::address::pane_of(&agent.pane_id, device)?,
                };
                Some((pane_id.to_owned(), connection.mark.clone()))
            })
            .collect()
    }

    /// Shows each finished pane's completion through a server that no
    /// longer reports it, before the lineage hands completions up, and saves
    /// the completions when they moved (`agent_state::apply_completions`).
    pub(super) fn apply_pane_completions(
        &mut self,
        agents: &mut [SidebarAgentSnapshot],
        target_id: Option<&str>,
        scope: ReadRecordScope<'_>,
        live_pane_ids: Option<&HashSet<String>>,
    ) {
        let mut completions = std::mem::take(&mut self.snapshot.ui_state.pane_completions);
        let mut changed = crate::agent_state::apply_completions(
            agents,
            &mut completions,
            self.read_connection(target_id),
        );
        if let Some(live_pane_ids) = live_pane_ids {
            changed |=
                crate::agent_state::prune_completions(&mut completions, live_pane_ids, scope);
        }
        self.snapshot.ui_state.pane_completions = completions;
        if changed {
            self.persist_ui_state();
        }
    }

    /// Raises the operator-focused pane's read record and sets the read axis
    /// on every row, then persists the record when it actually moved.
    ///
    /// This is the only place the read axis is decided, and the pane it reads
    /// is the one the operator chose, not the one the engine reports focused.
    /// Marking every pane in a tab seen the moment the tab is focused would
    /// clear three finished agents side by side together; Hide keeps its
    /// own pane-level record instead and never derives unread from the engine's
    /// `done` or `idle`, nor from a focus it merely inherited.
    ///
    /// The record moves on a real state change or an operator focus, not on
    /// every tick, so the save this triggers is not a per-tick disk write.
    pub(super) fn apply_pane_read_state(
        &mut self,
        agents: &mut [SidebarAgentSnapshot],
        scope: ReadRecordScope<'_>,
        live_pane_ids: Option<&HashSet<String>>,
    ) -> bool {
        let look = self.reading_local_look();
        let looked_at = look.iter().map(String::as_str).collect::<Vec<_>>();
        let mut records = std::mem::take(&mut self.snapshot.ui_state.pane_read_records);
        let mut changes = Vec::new();
        if let Some(live_pane_ids) = live_pane_ids {
            changes.extend(crate::agent_state::prune_read_records(
                &mut records,
                live_pane_ids,
                scope,
            ));
            self.local_read_connection
                .settled
                .retain(|pane_id| live_pane_ids.contains(pane_id));
        }
        let beyond = self.device_signals();
        changes.extend(crate::agent_state::apply_read_state(
            agents,
            beyond,
            &mut records,
            &mut self.local_read_connection,
            &looked_at,
        ));
        self.read_look.local = look;
        self.snapshot.ui_state.pane_read_records = records;
        let synced = self.sync_pane_status_from_agents(agents);
        let pruned = prune_pane_text_scales(
            &mut self.snapshot.ui_state.pane_text_scales,
            &self.snapshot.navigator.workspaces,
            agents,
            scope,
        );
        if changes.is_empty() && !pruned {
            return synced;
        }
        self.record_read_record_changes(&changes);
        true
    }

    /// What every device's agents send up their lineage now, for the read
    /// axis of this machine's agents, whose children may run on a device.
    pub(super) fn device_signals(&self) -> crate::agent_state::SentSignals {
        crate::agent_state::sent_signals(
            self.snapshot
                .status
                .remote
                .iter()
                .filter_map(|remote| remote.session.as_ref())
                .flat_map(|session| &session.agents),
        )
    }

    /// Re-runs the read axis over the agents already in the snapshot, for the
    /// moment the operator picks a pane without a new agent list arriving.
    pub(super) fn refresh_pane_read_state(&mut self) -> bool {
        let before = self.snapshot.navigator.agents.clone();
        let mut agents = std::mem::take(&mut self.snapshot.navigator.agents);
        self.apply_pane_read_state(&mut agents, ReadRecordScope::Retain, None);
        let changed = before != agents;
        self.snapshot.navigator.agents = agents;
        changed | self.refresh_inactive_groups() | self.sync_request_rows()
    }

    /// The panes the operator is looking at on one server: `focus`, that
    /// server's focus pane as the operator chose it, every agent a phone has
    /// open, this machine's panes a paired machine's screen shows in a
    /// window of this one (`look.rs`), and, while a screen of this machine
    /// shows, the panes a window shows outside their tab (`pane_viewing.rs`),
    /// so a session read beside another is read as it is in its own tab.
    /// These are the panes the read axis reads as of now
    /// (`agent_state::apply_read_state`).
    fn looked_at(&self, focus: Option<&str>) -> Vec<String> {
        let viewed = self.look.any_looks().then(|| self.pane_viewing.shown());
        focus
            .into_iter()
            .map(str::to_owned)
            .chain(self.look.phones().iter().cloned())
            .chain(self.look.looked_there().cloned())
            .chain(viewed.into_iter().flatten().cloned())
            .collect()
    }

    /// This machine's look: the focus pane the operator chose, while this
    /// machine is in front and the screen they chose it on shows, and a
    /// phone's. A device in front shows its own panes, not this machine's,
    /// as a device behind shows none of its (`remote_read_focus`).
    fn local_look(&self) -> Vec<String> {
        let in_front = self.device_in_front(self.node.as_str());
        self.looked_at(self.look.looking_focus().filter(|_| in_front))
    }

    /// A device's look: its own focus, as `remote_read_focus` filters it,
    /// and a phone's.
    fn device_look(&self, target_id: &str, session: &RemoteSessionSnapshot) -> Vec<String> {
        self.looked_at(self.remote_read_focus(target_id, session).as_deref())
    }

    /// The look this machine's rows are read with now. While a selection is
    /// under way (`look.rs`) it is the look the last completed one left, so
    /// a session that arrives meanwhile reads what the operator still looks
    /// at, a new turn there included, and no value the selection passes
    /// through; otherwise it is the look now.
    fn reading_local_look(&self) -> Vec<String> {
        if self.look.selecting() {
            self.read_look.local.clone()
        } else {
            self.local_look()
        }
    }

    /// The same for one device's rows.
    fn reading_device_look(&self, target_id: &str, session: &RemoteSessionSnapshot) -> Vec<String> {
        if self.look.selecting() {
            self.read_look
                .devices
                .get(target_id)
                .cloned()
                .unwrap_or_default()
        } else {
            self.device_look(target_id, session)
        }
    }

    /// The same for Hide Bot's threads.
    pub(super) fn reading_threads(&self) -> BTreeSet<u64> {
        if self.look.selecting() {
            self.read_look.threads.clone()
        } else {
            self.look.looked_threads()
        }
    }

    /// The same for every machine's rows.
    pub(super) fn reading_look(&self) -> OperatorLook {
        if self.look.selecting() {
            self.read_look.clone()
        } else {
            self.operator_look()
        }
    }

    /// The operator's look now on every machine whose rows are published.
    /// A device's look depends on its published session, so it is read
    /// while the sessions are in place. A device that is not connected keeps
    /// its last session's rows but shows none of its panes, so nothing on it
    /// is looked at until it answers again; the session a device has just
    /// answered with is read with its look as it arrives
    /// (`apply_remote_read_state`).
    pub(super) fn operator_look(&self) -> OperatorLook {
        OperatorLook {
            local: self.local_look(),
            threads: self.look.looked_threads(),
            devices: self
                .snapshot
                .status
                .remote
                .iter()
                .filter_map(|remote| {
                    let session = remote.session.as_ref()?;
                    let look = if remote.state == "connected" {
                        self.device_look(&remote.target_id, session)
                    } else {
                        Vec::new()
                    };
                    Some((remote.target_id.clone(), look))
                })
                .collect(),
        }
    }

    /// The focus a device's own server reports, counted as the operator's
    /// look only while that device is in front, brought there on a screen
    /// that still shows (`LookInputs::chosen_shows`), and the pane is in a
    /// tab its window shows. Hide never focuses a remote pane itself.
    fn remote_read_focus(
        &self,
        target_id: &str,
        session: &RemoteSessionSnapshot,
    ) -> Option<String> {
        session.focused_pane_id.clone().filter(|pane| {
            if self.workspace_views.is_none() {
                return true;
            }
            if !self.device_in_front(target_id) || !self.look.chosen_shows() {
                return false;
            }
            self.node_shown_agent_tabs(target_id).is_none_or(|shown| {
                session
                    .workspaces
                    .iter()
                    .flat_map(|workspace| &workspace.checkouts)
                    .flat_map(|checkout| &checkout.tabs)
                    .any(|tab| {
                        tab.id.as_ref().is_some_and(|id| shown.contains(id))
                            && tab.panes.iter().any(|entry| &entry.id == pane)
                    })
            })
        })
    }

    /// Re-runs the read axis over every row already published, this
    /// machine's and each device's, for a look that arrived without a new
    /// agent list: the operator's look moved (`follow_operator_look`) or a
    /// request view result was opened. A device's rows are read with the
    /// same looks its next sync reads them with (`apply_remote_read_state`).
    pub(super) fn refresh_read_state_everywhere(&mut self) -> bool {
        // Read before the rows are taken out below: which of a device's tabs
        // its window shows is asked of its published session.
        let look = self.reading_look();
        let mut records = std::mem::take(&mut self.snapshot.ui_state.pane_read_records);
        let mut remotes = std::mem::take(&mut self.snapshot.status.remote);
        let mut changes = Vec::new();
        let mut changed = false;
        for remote in &mut remotes {
            let Some(session) = remote.session.as_mut() else {
                continue;
            };
            let looked_at = look
                .devices
                .get(&remote.target_id)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let before = session.agents.clone();
            changes.extend(crate::agent_state::apply_read_state(
                &mut session.agents,
                Default::default(),
                &mut records,
                self.read_connection(Some(&remote.target_id)),
                &looked_at.iter().map(String::as_str).collect::<Vec<_>>(),
            ));
            if before != session.agents {
                self.project_published_remote_rows(&remote.target_id, session);
                self.reread_device_raw_session(&remote.target_id, looked_at, &mut records);
                changed = true;
            }
        }
        self.snapshot.status.remote = remotes;
        self.snapshot.ui_state.pane_read_records = records;
        if !changes.is_empty() {
            self.record_read_record_changes(&changes);
        }
        // This machine's rows last, with every device's back in place: they
        // read what a device's agents send up their lineage now, and the
        // groups, presence and request rows follow every machine's rows.
        let local = self.refresh_pane_read_state();
        let threads = self.refresh_thread_read_state();
        self.read_look = look;
        changed | local | threads
    }

    /// Reads the device's kept session (`device_raw_sessions`) with the look
    /// its published rows were just read with. The kept session holds the
    /// rows as its arrival read them; a catalog refresh derives the published
    /// session from it again, and the same session arriving again is matched
    /// against it, so left behind it would bring a read row back to 읽을 것
    /// and make that session a change.
    fn reread_device_raw_session(
        &mut self,
        target_id: &str,
        looked_at: &[String],
        records: &mut BTreeMap<String, crate::model::PaneReadRecord>,
    ) {
        let Some(mut raw) = self.device_raw_sessions.remove(target_id) else {
            return;
        };
        crate::agent_state::apply_read_state(
            &mut raw.agents,
            Default::default(),
            records,
            self.read_connection(Some(target_id)),
            &looked_at.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        self.project_remote_rows(target_id, &mut raw);
        self.device_raw_sessions.insert(target_id.to_owned(), raw);
    }

    /// What a device's tree shows of its agent rows, as a device's own read
    /// leaves the session it sent: each pane's status and close checks, each
    /// tab's agent and label, each strip entry's identity, the checkout
    /// summaries, and the pane relations projected from the rows. The session
    /// kept as it arrived (`device_raw_sessions`) carries this.
    fn project_remote_rows(&self, target_id: &str, session: &mut RemoteSessionSnapshot) -> bool {
        let status = sync_pane_status(
            &mut session.workspaces,
            &session.agents,
            session.focused_pane_id.as_deref(),
            self.sleep_machine(target_id),
        );
        status | sync_remote_pane_relations(session)
    }

    /// The same for the device's published session after a moved look read
    /// its rows: the pane, tab and strip as above, and each pane's delegated
    /// work judged again against the device's kit, as the session's
    /// derivation judges it (`judge_device_pane_children`), whose chips carry
    /// each child's read.
    fn project_published_remote_rows(&self, target_id: &str, session: &mut RemoteSessionSnapshot) {
        sync_pane_status(
            &mut session.workspaces,
            &session.agents,
            session.focused_pane_id.as_deref(),
            self.sleep_machine(target_id),
        );
        self.judge_device_pane_children(target_id, session);
    }

    /// A phone opened or closed an agent's detail, or went away: `pane_ids`
    /// is every agent the phones have open now. Each is read as the
    /// desktop's focus pane is while it stays open, so a turn it finishes
    /// meanwhile is read too; one no longer open keeps the record it was
    /// last read with. Nothing else moves: the desktop's focus, its tabs, a
    /// sleeping agent (a look from the phone does not wake it) and every
    /// attach stay as they are.
    pub(super) fn set_phone_viewing(&mut self, pane_ids: Vec<String>, threads: Vec<u64>) -> bool {
        let named = pane_ids.len().max(threads.len());
        if named > MAX_PHONE_VIEWED_PANES {
            self.push_diagnostic(
                "pane.phone_viewing.refused",
                format!(
                    "A phone look named {named} agents or threads; at most {MAX_PHONE_VIEWED_PANES} of each are open at once"
                ),
            );
            return false;
        }
        let viewed = pane_ids.into_iter().collect::<BTreeSet<_>>();
        let threads = threads.into_iter().collect::<BTreeSet<_>>();
        if &viewed == self.look.phones() && &threads == self.look.phone_threads() {
            return false;
        }
        crate::diagnostic!(serde_json::json!({
            "component": "runtime", "kind": "pane.phone_viewing",
            "pane_ids": viewed,
            "threads": threads,
        }));
        // The phone's look moved; it is read when the selection that carried
        // it completes (`look.rs`).
        self.set_phone_look(viewed, threads)
    }

    /// Applies the read axis to one remote target's agent rows.
    ///
    /// A pane is a pane: a remote row earns its read record the same way a
    /// local one does, from the focus its own server reports, because Hide
    /// never focuses a remote pane itself. Eviction is scoped to this target's
    /// pane id prefix, so a local sync cannot drop what this pass wrote and
    /// this pass cannot drop another target's records.
    ///
    /// The remote pane tree arrives freshly projected on every sync, with no
    /// read axis applied, so it is synced whether or not the ledger moved.
    pub(super) fn apply_remote_read_state(
        &mut self,
        target_id: &str,
        session: &mut RemoteSessionSnapshot,
        live_pane_ids: &HashSet<String>,
    ) -> bool {
        let look = self.reading_device_look(target_id, session);
        // The lineage comes first because the read fingerprint carries what
        // each row's descendants are doing, and that is only known once the
        // tree is built (PRD B5).
        let lineage_pruned = crate::agent_state::prune_lineage_expansion(
            &mut self.snapshot.ui_state.expanded_agent_pane_ids,
            &session.agents,
            ReadRecordScope::Remote(target_id),
        ) | crate::agent_state::prune_lineage_expansion(
            &mut self.snapshot.ui_state.sessions_expanded_agent_pane_ids,
            &session.agents,
            ReadRecordScope::Remote(target_id),
        );
        self.apply_pane_completions(
            &mut session.agents,
            Some(target_id),
            ReadRecordScope::Remote(target_id),
            Some(live_pane_ids),
        );
        self.apply_pane_launches(
            &mut session.agents,
            ReadRecordScope::Remote(target_id),
            Some(live_pane_ids),
        );
        self.lay_start_prompts(
            &mut session.agents,
            ReadRecordScope::Remote(target_id),
            Some(live_pane_ids),
        );
        self.lay_unseen_views(&mut session.agents);
        self.lay_human_turns(&mut session.agents);
        // A device's row a Hide Bot thread of this core keeps is laid before
        // the read axis, as at every later pass.
        self.lay_bot_work(&mut session.agents);
        crate::agent_state::apply_lineage(
            &mut session.agents,
            &session.workspaces,
            &self.snapshot.ui_state.expanded_agent_pane_ids,
        );
        let mut records = std::mem::take(&mut self.snapshot.ui_state.pane_read_records);
        let mut changes = crate::agent_state::prune_read_records(
            &mut records,
            live_pane_ids,
            ReadRecordScope::Remote(target_id),
        );
        let connection = self.read_connection(Some(target_id));
        connection
            .settled
            .retain(|pane_id| live_pane_ids.contains(pane_id));
        // A device's agents have no descendants on another machine: an
        // agent there cannot start one elsewhere (`machine_not_permitted`).
        changes.extend(crate::agent_state::apply_read_state(
            &mut session.agents,
            Default::default(),
            &mut records,
            connection,
            &look.iter().map(String::as_str).collect::<Vec<_>>(),
        ));
        self.read_look.devices.insert(target_id.to_owned(), look);
        self.snapshot.ui_state.pane_read_records = records;
        if lineage_pruned {
            self.persist_ui_state();
        }
        self.project_remote_rows(target_id, session);
        let pruned = prune_pane_text_scales(
            &mut self.snapshot.ui_state.pane_text_scales,
            &session.workspaces,
            &session.agents,
            ReadRecordScope::Remote(target_id),
        );
        if changes.is_empty() && !pruned && !lineage_pruned {
            // These copies were just projected from the engine, not the previous
            // published snapshot. The caller compares the completed session;
            // applying read/status fields alone is not a new runtime change.
            return false;
        }
        self.record_read_record_changes(&changes);
        true
    }

    /// Logs each read record move and saves the ledger.
    ///
    /// The record moves on a real state change, a focus move, or a pane going
    /// away, not on every tick, so the save this triggers is not a per-tick
    /// disk write.
    pub(super) fn record_read_record_changes(
        &mut self,
        changes: &[crate::agent_state::ReadRecordChange],
    ) {
        for change in changes {
            crate::diagnostic!(serde_json::json!({
                "component": "session",
                "kind": "pane.read_record",
                "pane_id": change.pane_id,
                "evicted": change.evicted,
                "state_change_seq": change.record.state_change_seq,
                "demand": change.record.demand,
                "activity": change.record.activity,
                "server": change.record.server,
                "unread": change.record.unread,
            }));
        }
        self.keep_unseen_reads(changes);
        self.persist_ui_state();
    }

    /// Copies each local pane's status word and close-confirmation answer from
    /// the agent rows that just had the read axis applied.
    pub(super) fn sync_pane_status_from_agents(&mut self, agents: &[SidebarAgentSnapshot]) -> bool {
        sync_pane_status(
            &mut self.snapshot.navigator.workspaces,
            agents,
            self.snapshot.focused.pane_id.as_deref(),
            crate::agent_sleep::SleepMachine::Core,
        )
    }

    /// A sleeping project the operator opened stays open only until one of
    /// its agents wakes or starts; the next time it falls asleep it starts
    /// folded again (PRD sidebar-titlebar-refresh D-19). Only an awake agent
    /// row ends it: a key whose project is not listed, or is listed with no
    /// agent row at all, is kept, as a reconnect can publish no rows for a
    /// moment. Returns whether a key left, after asking for the save.
    fn forget_woken_asleep_folds(&mut self) -> bool {
        if !self
            .snapshot
            .ui_state
            .session_open_folds
            .iter()
            .any(|key| key.starts_with("asleep/"))
        {
            return false;
        }
        let by_pane = self.agent_rows_by_pane();
        let woken: HashSet<String> = self
            .snapshot
            .navigator
            .workspaces
            .iter()
            .chain(
                self.snapshot
                    .status
                    .remote
                    .iter()
                    .filter_map(|remote| remote.session.as_ref())
                    .flat_map(|session| &session.workspaces),
            )
            .filter(|workspace| {
                let (presence, has_rows) = crate::project_context::agent_presence(
                    workspace,
                    &by_pane,
                    &self.snapshot.navigator.sleeping_sessions,
                    &[],
                );
                // Rows and none asleep: an agent there is awake.
                has_rows && presence.asleep.is_none()
            })
            .map(|workspace| crate::project_context::asleep_fold_key(&workspace.id))
            .collect();
        drop(by_pane);
        let folds = &mut self.snapshot.ui_state.session_open_folds;
        let before = folds.len();
        folds.retain(|key| !woken.contains(key));
        if folds.len() == before {
            return false;
        }
        self.persist_ui_state();
        true
    }

    /// Every agent row the core lists, here and on each device session, by pane.
    fn agent_rows_by_pane(&self) -> HashMap<&str, &SidebarAgentSnapshot> {
        self.snapshot
            .navigator
            .agents
            .iter()
            .chain(
                self.snapshot
                    .status
                    .remote
                    .iter()
                    .filter_map(|remote| remote.session.as_ref())
                    .flat_map(|session| &session.agents),
            )
            .map(|agent| (agent.pane_id.as_str(), agent))
            .collect()
    }

    /// Recomputes the two inactive folds from current core facts. No row is
    /// moved or copied: the full collections stay authoritative for search,
    /// focus, and non-sidebar consumers.
    pub(super) fn refresh_inactive_groups(&mut self) -> bool {
        // A bootstrap or reconnect can temporarily publish no catalog rows.
        // Like recent checkouts, remembered folds leave only on explicit removal.
        let mut changed = self.forget_woken_asleep_folds();
        changed |= crate::project_context::refresh_inactive_groups(
            &mut self.snapshot.navigator,
            &self.snapshot.ui_state,
            unix_milliseconds(),
        );
        // The time that moves a checkout under Inactive reaches device
        // sessions too, through the fold their derive uses.
        let now = unix_milliseconds();
        let window = self.snapshot.navigator.focused_checkout_id.clone();
        for remote in &mut self.snapshot.status.remote {
            if let Some(session) = &mut remote.session {
                let agents = session
                    .agents
                    .iter()
                    .map(|row| (row.pane_id.as_str(), row))
                    .collect();
                let focused = crate::project_context::device_fold_focus(window.as_deref(), session);
                for workspace in &mut session.workspaces {
                    let before = (
                        workspace.session_folds.clone(),
                        workspace.inactive_checkouts.clone(),
                        workspace.agent_presence.clone(),
                    );
                    crate::project_context::refresh_device_folds(
                        workspace,
                        &agents,
                        &self.snapshot.navigator.sleeping_sessions,
                        &self.snapshot.ui_state,
                        focused.as_deref(),
                        now,
                    );
                    changed |= workspace.session_folds != before.0
                        || workspace.inactive_checkouts != before.1
                        || workspace.agent_presence != before.2;
                }
            }
        }
        changed | self.refresh_agent_scopes()
    }

    /// Drops the conversation choice of every pane that is no longer an
    /// eligible agent pane. Nothing is added here: a pane shows its terminal
    /// until the operator asks for the conversation, so the set only ever
    /// grows through `toggle_conversation`.
    pub(super) fn sync_conversation_modes(&mut self, agents: &[SidebarAgentSnapshot]) -> bool {
        let live: BTreeSet<String> = agents
            .iter()
            .filter(|agent| conversation_agent_kind(&agent.agent_kind))
            .map(|agent| agent.pane_id.clone())
            .collect();
        let conversation = &mut self.snapshot.ui_state.conversation_pane_ids;
        let before = conversation.len();
        conversation.retain(|pane_id| live.contains(pane_id));
        before != conversation.len()
    }

    /// Whether each agent runtime's hook is in on this machine, read once for
    /// a pass: Claude Code's and Codex's from their files, the others' from
    /// this Mac's kit, the one place that judges them, rather than holding
    /// the kit across the pass.
    pub(super) fn local_hook_statuses(&self) -> LocalHookStatuses {
        let local_kit = self.kit_states.get(self.node.as_str());
        LocalHookStatuses {
            diagnosis: self.hook_diagnosis.clone(),
            from_kit: hide_agent_adapter::HookDialect::ALL
                .into_iter()
                .filter(|dialect| hide_agent_hooks::AgentRuntime::from_dialect(*dialect).is_none())
                .map(|dialect| {
                    let status =
                        local_kit.and_then(|kit| crate::agent_hooks::kit_hook_status(kit, dialect));
                    (dialect, status)
                })
                .collect(),
        }
    }

    /// Lays on each of this machine's rows how many subagents its session
    /// runs now, before the lineage that waits on them, from the same hook
    /// observation the pane header's children are judged from
    /// (`sidebar::running_subagents`). A device's rows are laid where its
    /// session is judged (`judge_device_pane_children`).
    pub(super) fn lay_subagents(&self, agents: &mut [SidebarAgentSnapshot]) {
        let statuses = self.local_hook_statuses();
        for agent in agents
            .iter_mut()
            .filter(|agent| !crate::address::is_device_scoped(&agent.pane_id))
        {
            let tokens = self
                .pane_hook_tokens
                .get(&agent.pane_id)
                .unwrap_or(&crate::agent_hooks::NO_TOKENS);
            (agent.subagents, agent.subagent_rows) =
                crate::sidebar::running_subagents(&agent.agent_kind, tokens, &|dialect| {
                    statuses.status_of(dialect)
                });
        }
    }

    /// Refills every pane's child summary and breadcrumb from the final agent
    /// list.
    ///
    /// It runs after the read axis and the lineage, not while the panes are
    /// built: a chip's mark and emphasis come from the group, the group comes
    /// from the read axis, and the children come from the lineage, so a pass
    /// that ran earlier would publish a chip row describing a state the
    /// sidebar had already moved past.
    pub(super) fn sync_pane_lineage(&mut self) -> bool {
        let agents = std::mem::take(&mut self.snapshot.navigator.agents);
        let statuses = self.local_hook_statuses();
        let local_kit = self.kit_states.get(self.node.as_str());
        let codex_daemon_on = local_kit.is_some_and(crate::model::KitSnapshot::shares_codex_server);
        let status_of = |dialect| statuses.status_of(dialect);
        let kit_updates: Vec<(&'static str, hide_kit::AgentUpdate)> = local_kit
            .map(|kit| {
                hide_agent_adapter::ADAPTERS
                    .iter()
                    .filter_map(|row| {
                        crate::agent_hooks::kit_update(kit, row.id).map(|update| (row.id, update))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let update_of = |kind: &str| {
            let id = hide_agent_adapter::adapter(kind)?.id;
            kit_updates
                .iter()
                .find(|(known, _)| *known == id)
                .map(|(_, update)| update.clone())
        };
        let previous_badges = self
            .update_badges
            .remove(self.node.as_str())
            .unwrap_or_default();
        let observations = &self.delivery_observations;
        let unreadable = |pane: &str| {
            observations
                .get(pane)
                .is_some_and(|observation| observation.unreadable.is_some())
        };
        let node = self.node.as_str();
        let in_background = &self.agents_in_background;
        let background =
            |pane: &str, session: Option<&str>| in_background.holds(node, pane, session);
        let updates = crate::sidebar::PaneUpdates {
            update_of: &update_of,
            badged: &previous_badges,
            unreadable: &unreadable,
            background: &background,
        };
        let mut changed = false;
        let mut reopen_scope = ReopenScope::default();
        let mut delegated_tabs_changed = false;
        // A tab is the operator's whenever it holds an agent they own. One
        // holding only delegated children is the pile this change exists to
        // take off the strip (PRD B1).
        for tab in self
            .snapshot
            .navigator
            .workspaces
            .iter_mut()
            .flat_map(|workspace| workspace.checkouts.iter_mut())
            .flat_map(|checkout| checkout.tabs.iter_mut())
        {
            let delegated = crate::agent_state::tab_is_delegated(&tab.panes, &agents);
            if tab.delegated != delegated {
                tab.delegated = delegated;
                delegated_tabs_changed = true;
            }
        }
        for pane in self
            .snapshot
            .navigator
            .workspaces
            .iter_mut()
            .flat_map(|workspace| workspace.checkouts.iter_mut())
            .flat_map(|checkout| checkout.tabs.iter_mut())
            .flat_map(|tab| tab.panes.iter_mut())
        {
            // A remote pane's answer is fixed and was decided where it was
            // projected; the local hook state says nothing about it.
            if crate::address::is_device_scoped(&pane.id) {
                continue;
            }
            let tokens = self
                .pane_hook_tokens
                .get(&pane.id)
                .unwrap_or(&crate::agent_hooks::NO_TOKENS);
            let mut children = crate::sidebar::project_pane_children_connected(
                &agents,
                &pane.id,
                tokens,
                &status_of,
                codex_daemon_on,
                &updates,
            );
            reopen_scope.panes.insert(pane.id.clone());
            match children
                .as_mut()
                .and_then(|children| children.connection.as_mut())
            {
                Some(connection) if connection.connected => {
                    reopen_scope.connected.insert(pane.id.clone());
                }
                Some(connection) => {
                    connection.reopen = self.pane_reopens.get(&pane.id).copied();
                    reopen_scope.not_connected.insert(pane.id.clone());
                }
                None => {}
            }
            let lineage_path = crate::sidebar::project_lineage_path(&agents, &pane.id);
            // The fork's source is named once the lineage pass has read it.
            let forked_from = agents
                .iter()
                .find(|agent| agent.pane_id == pane.id)
                .and_then(|agent| agent.forked_from.clone());
            if pane.fork.forked_from != forked_from {
                pane.fork.forked_from = forked_from;
                changed = true;
            }
            if pane.children != children {
                pane.children = children;
                changed = true;
            }
            if pane.lineage_path != lineage_path {
                pane.lineage_path = lineage_path;
                changed = true;
            }
        }
        let (badged, newly) = crate::sidebar::update_badged_sessions(
            &agents,
            self.snapshot
                .navigator
                .workspaces
                .iter()
                .flat_map(|workspace| workspace.checkouts.iter())
                .flat_map(|checkout| checkout.tabs.iter())
                .flat_map(|tab| tab.panes.iter())
                .filter(|pane| !crate::address::is_device_scoped(&pane.id))
                .map(|pane| (pane.id.as_str(), pane.children.as_ref())),
            &previous_badges,
        );
        if !badged.is_empty() {
            self.update_badges
                .insert(self.node.as_str().to_owned(), badged);
        }
        if newly {
            let node = self.node.clone();
            self.request_machine_kit_read(node.as_str());
        }
        self.snapshot.navigator.agents = agents;
        self.pane_reopens.retain(|pane_id, state| {
            !reopen_scope.connected.contains(pane_id)
                && (reopen_scope.not_connected.contains(pane_id)
                    || (matches!(state, crate::model::PaneReopenSnapshot::Pending)
                        && reopen_scope.panes.contains(pane_id)))
        });
        let hooks = crate::model::AgentHooksSnapshot {
            last_report_failure: self
                .hook_diagnosis
                .as_ref()
                .and_then(|diagnosis| diagnosis.last_report_failure.as_ref())
                .map(|failure| failure.message()),
        };
        if self.snapshot.status.agent_hooks != hooks {
            self.snapshot.status.agent_hooks = hooks;
            changed = true;
        }
        if delegated_tabs_changed {
            self.rebuild_tab_strips();
            self.sync_agent_lineage_layouts();
        }
        // The lineage decided `delegated` after the read pass named the
        // strip entries, so the chip they carry is refreshed here.
        changed |= sync_strip_agent_identity(
            &mut self.snapshot.navigator.workspaces,
            &self.snapshot.navigator.agents,
        );
        changed |= self.refresh_agent_sessions();
        changed | delegated_tabs_changed | self.refresh_inactive_groups()
    }

    /// Marks the tabs that exist only to hold delegated children, and asks
    /// the engine to move any child still sharing its parent's tab into one,
    /// and any session a bot thread started into that thread's tab
    /// (`desk::thread_tab`), and files the tab of a spawn that names a group
    /// (`spawn_group`): the one step that places a pane Hide did not open
    /// where it goes.
    ///
    /// Detection is the same on every pass, so a child that arrives while
    /// Hide is running and a child already split when Hide started are the
    /// same case and take the same path (PRD B1, B3, D-44). The engine keeps
    /// owning split geometry and the PTY size, so the pane is really moved
    /// rather than merely left undrawn (PRD D-15).
    pub(super) fn relocate_delegated_child_panes(&mut self) -> bool {
        let now = unix_milliseconds();
        let asked = self.relocate_panes_at(now);
        self.place_grouped_spawns(now) | asked
    }

    /// The placing pass at `now`, the moment each retry interval is judged
    /// by (`relocate_delegated_child_panes`, `tick_relocation_retries`).
    fn relocate_panes_at(&mut self, now: u64) -> bool {
        // Where the engine currently holds each pane. The layout is the only place
        // that carries the engine's own workspace and tab ids for a pane.
        let placement = self
            .snapshot
            .pane_layouts
            .iter()
            .flat_map(|layout| {
                layout
                    .pane_ids()
                    .into_iter()
                    .map(|pane_id| {
                        (
                            pane_id.to_owned(),
                            (layout.workspace_id.clone(), layout.tab_id.clone()),
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<BTreeMap<_, _>>();
        // A join answered before the read this pass brings is over: its
        // layout shows the pane in its thread's tab, placed below, or
        // anywhere else (still where it was, or moved on), asked again after
        // its interval. Its tabs go on either way.
        let mut released = Vec::new();
        for asked in self.pane_relocations_in_flight.values_mut() {
            if asked
                .join
                .as_ref()
                .is_some_and(|join| join.wait == JoinWait::Read)
            {
                released.extend(asked.join.take().map(|join| [join.into, join.from]));
            }
        }
        // A pane waits while its join holds its tabs, and for the retry
        // interval after any ask.
        let waiting = |relocations: &BTreeMap<String, Relocation>, pane: &str| {
            relocations.get(pane).is_some_and(|asked| {
                asked.join.is_some()
                    || now.saturating_sub(asked.asked_at) < RELOCATION_RETRY_INTERVAL_MS
            })
        };
        let mut requests = Vec::new();
        let mut settled = Vec::new();
        // Read from the ledger only once a delegated child reaches the check.
        let mut beside = None;
        for agent in &self.snapshot.navigator.agents {
            // A bot thread's own sessions are placed below, from its work.
            if agent.bot_owner.is_some() && agent.lineage_depth == 0 {
                continue;
            }
            if !agent.delegated
                || crate::address::is_device_scoped(&agent.pane_id)
                || self.manually_placed_pane(&agent.pane_id)
                || beside
                    .get_or_insert_with(|| self.beside_spawned_panes())
                    .contains(agent.pane_id.as_str())
            {
                continue;
            }
            let Some(parent_pane_id) = agent.lineage_parent_pane_id.as_deref() else {
                continue;
            };
            let (Some((workspace_id, tab_id)), Some((_, parent_tab_id))) =
                (placement.get(&agent.pane_id), placement.get(parent_pane_id))
            else {
                continue;
            };
            if tab_id != parent_tab_id {
                settled.push(agent.pane_id.clone());
                continue;
            }
            if waiting(&self.pane_relocations_in_flight, &agent.pane_id) {
                continue;
            }
            requests.push(PaneControlAction::MoveToNewTab {
                pane_id: agent.pane_id.clone(),
                workspace_id: workspace_id.clone(),
                label: agent.id.clone(),
            });
        }
        // A bot thread's own starts on this machine, each by the spawn the
        // thread made for it, a Conductor it handed off among them (by who
        // started it, `bot_starts`), read from the ledger rather than the
        // rows, which come as each agent is read: a thread's first session
        // makes its tab, so sessions found on one pass (an update, a
        // restart) are placed in the order they started, the ledger's.
        let node = self.node.as_str();
        let mut placing = Vec::new();
        let mut seen = HashSet::new();
        for work in self.bot_starts() {
            let Some(intent) = &work.intent else {
                continue;
            };
            let pane = work.pane(node);
            if crate::address::is_device_scoped(&pane)
                || !placement.contains_key(&pane)
                || self.manually_placed_pane(&pane)
                || !seen.insert(pane.clone())
            {
                continue;
            }
            placing.push((pane, work.thread, intent.clone()));
        }
        // In the order each thread started them (its line's `spawned`), not
        // the ledger's, which lists registered sessions before ones still
        // owed their registration: a thread's first session makes its tab
        // whichever registered first.
        placing.sort_by_cached_key(|(_, thread, intent)| {
            self.desk
                .thread_started_at(*thread, intent)
                .unwrap_or(usize::MAX)
        });
        let mut joins = Vec::new();
        let mut retry = Vec::new();
        for (pane_id, thread, intent) in placing {
            // A session already in its thread's tab is settled even while its
            // move waits for an answer; only a new request waits. One whose
            // thread tab's layout is unread records nothing: the frame that
            // brings the layout runs this step again, and nothing else would.
            match self.desk_thread_place(&pane_id, thread, &intent) {
                super::desk::thread_tab::ThreadPlace::Settled => settled.push(pane_id),
                super::desk::thread_tab::ThreadPlace::Unread => {}
                _ if waiting(&self.pane_relocations_in_flight, &pane_id) => {}
                super::desk::thread_tab::ThreadPlace::Retry => retry.push(pane_id),
                super::desk::thread_tab::ThreadPlace::Join(join) => joins.push((pane_id, join)),
            }
        }
        // A join is one geometry operation of the tab it leaves and of the
        // thread's tab, so it waits for both to be free, holding them from
        // the ask (`JoinHold`), and a tab takes one join at a time: the next
        // session halves the layout the last one left.
        let mut held = std::collections::HashSet::new();
        let mut asks = Vec::new();
        for (pane_id, join) in joins {
            let Some((_, from)) = placement.get(&pane_id) else {
                continue;
            };
            if [&join.tab, from]
                .into_iter()
                .any(|tab| held.contains(tab) || self.thread_join_waits_for(tab))
            {
                continue;
            }
            held.insert(join.tab.clone());
            held.insert(from.clone());
            asks.push((
                PaneControlAction::MoveBeside {
                    pane_id,
                    tab_id: join.tab.clone(),
                    target_pane_id: join.target,
                    down: join.down,
                },
                Some(JoinHold {
                    into: join.tab,
                    from: from.clone(),
                    wait: JoinWait::Moving,
                }),
            ));
        }
        asks.extend(requests.into_iter().map(|action| (action, None)));
        // A move is done when the engine's layout shows the pane where it
        // goes, not when the engine acknowledges the request: the
        // acknowledgement can arrive before that layout, and a pass in
        // between would move it a second time. A pane the engine no longer
        // reports can never answer, so its record is dropped rather than
        // held forever.
        self.pane_relocations_in_flight.retain(|pane_id, asked| {
            let keep = placement.contains_key(pane_id) && !settled.contains(pane_id);
            if !keep {
                released.extend(asked.join.take().map(|join| [join.into, join.from]));
            }
            keep
        });
        for pane_id in retry {
            self.pane_relocations_in_flight.insert(
                pane_id,
                Relocation {
                    asked_at: now,
                    join: None,
                },
            );
        }
        // What waited behind a join that ended goes on now.
        for tab in released.into_iter().flatten() {
            self.pump_geometry_queue(&tab);
        }
        if asks.is_empty() {
            return false;
        }
        let Some(context) = self.live.as_ref().cloned() else {
            return false;
        };
        for (action, join) in asks {
            let pane_id = action.pane_id().to_owned();
            self.pane_relocations_in_flight.insert(
                pane_id.clone(),
                Relocation {
                    asked_at: now,
                    join,
                },
            );
            if let Err(message) = live::spawn_pane_control(context.clone(), action) {
                // Asked again after the interval, its tabs free meanwhile.
                self.relocation_refused(&pane_id);
                self.push_diagnostic(
                    "lineage.relocate_failed",
                    format!("Could not move pane {pane_id}: {message}"),
                );
            }
        }
        true
    }

    /// Whether a join into or out of `tab` has to wait: the tab's geometry
    /// line is busy, a close of it is on its way, which a pane arriving
    /// would not be part of, or it is zoomed, which the engine moves nothing
    /// into or out of (`ZOOMED_TAB`); the layout that ends any of them runs
    /// the placing step again.
    fn thread_join_waits_for(&self, tab: &str) -> bool {
        self.geometry_tab_busy(tab)
            || self
                .snapshot
                .pane_layouts
                .iter()
                .any(|layout| layout.tab_id == tab && layout.zoomed)
            || self.close_operations.values().any(|operation| {
                operation.scope_id == tab
                    && matches!(
                        operation.phase.as_str(),
                        "preparing" | "capturing" | "transmitting" | "awaiting_topology"
                    )
            })
    }

    /// A pane move refused, or asked with no layout yet showing it, is asked
    /// again once its interval ends (`RELOCATION_RETRY_INTERVAL_MS`): any
    /// placing pass after that asks it, but a quiet machine brings none, so
    /// the operation tick runs the pass once for each interval that ended
    /// since it last looked. A move still refused is asked again by that
    /// pass and looked at once more an interval later, never in between. A
    /// spawn whose checkout had no room for its group is tried again by the
    /// same interval.
    pub(crate) fn tick_relocation_retries(&mut self, now_unix_ms: u64) -> bool {
        let since = std::mem::replace(&mut self.relocation_retries_looked_ms, now_unix_ms);
        let due = self.pane_relocations_in_flight.values().any(|asked| {
            let at = asked.asked_at.saturating_add(RELOCATION_RETRY_INTERVAL_MS);
            asked.join.is_none() && since < at && at <= now_unix_ms
        });
        let asked = due && self.relocate_panes_at(now_unix_ms);
        let grouped =
            self.spawn_groups.due(since, now_unix_ms) && self.place_grouped_spawns(now_unix_ms);
        asked | grouped
    }

    /// Whether a bot thread session's join holds `tab` (`JoinHold`).
    pub(super) fn thread_join_holds_tab(&self, tab: &str) -> bool {
        self.pane_relocations_in_flight
            .values()
            .filter_map(|asked| asked.join.as_ref())
            .any(|join| join.into == tab || join.from == tab)
    }

    /// The engine answered the join of `pane`, or its answer was lost: a
    /// fresh topology read is asked for, and the first layout read after
    /// now says where the pane is (`release_join_barriers`).
    pub(super) fn relocation_answered(&mut self, pane: &str) {
        let Some(join) = self
            .pane_relocations_in_flight
            .get_mut(pane)
            .and_then(|asked| asked.join.as_mut())
        else {
            return;
        };
        join.wait = JoinWait::Answered(std::time::Instant::now());
        if let Some(waker) = &self.republish_waker {
            waker.refresh_topology();
        }
    }

    /// The engine refused the move of `pane`, or its worker never started:
    /// the tabs its join held go on at once, and the pane is asked again once
    /// an interval from the refusal ends, which the operation tick looks for
    /// however late the refusal came, past the end of the ask's own interval
    /// too (`tick_relocation_retries`).
    pub(super) fn relocation_refused(&mut self, pane: &str) {
        let Some(asked) = self.pane_relocations_in_flight.get_mut(pane) else {
            return;
        };
        asked.asked_at = unix_milliseconds();
        let Some(join) = asked.join.take() else {
            return;
        };
        self.pump_geometry_queue(&join.into);
        self.pump_geometry_queue(&join.from);
    }

    /// A topology read of this machine begun at `started` reached the core:
    /// each join answered before it is judged by the layout it brings, on
    /// the placing pass of the same publish.
    pub(crate) fn release_join_barriers(
        &mut self,
        device: Option<&str>,
        started: std::time::Instant,
    ) {
        if device.is_some_and(|device| device != self.node.as_str()) {
            return;
        }
        for join in self
            .pane_relocations_in_flight
            .values_mut()
            .filter_map(|asked| asked.join.as_mut())
        {
            if matches!(join.wait, JoinWait::Answered(at) if at <= started) {
                join.wait = JoinWait::Read;
            }
        }
    }

    /// The panes of this machine's live agents that a spawn opened beside
    /// its caller (`hide agent spawn --beside`), which stay in the caller's
    /// tab. Keyed by the spawn's child record, so a restarted Hide or the engine
    /// that rebinds the child to its pane keeps it there too.
    fn beside_spawned_panes(&self) -> std::collections::HashSet<&str> {
        let Ok(ledger) = self.delivery_ledger.as_ref() else {
            return Default::default();
        };
        let children: std::collections::HashSet<&str> = ledger
            .spawns
            .iter()
            .filter(|spawn| spawn.beside && spawn.machine.is_none())
            .filter_map(|spawn| spawn.child.as_deref())
            .collect();
        if children.is_empty() {
            return Default::default();
        }
        ledger
            .agents
            .iter()
            .filter(|agent| {
                !agent.ended
                    && agent.machine == self.node.as_str()
                    && children.contains(agent.id.as_str())
            })
            .map(|agent| agent.pane.as_str())
            .collect()
    }

    /// The operator's provider choice once the settings file has been read.
    pub(crate) fn label_ai_settings(&self) -> Option<hide_ai::AiSettings> {
        self.ai_settings.clone()
    }

    pub(crate) fn install_label_services(
        &mut self,
        services: std::sync::Arc<crate::labels::LabelServices>,
    ) {
        self.label_services = Some(services);
    }

    /// Whether the readers that only feed a window should run.
    pub(crate) fn ui_attached(&self) -> bool {
        self.ui_attached
    }

    /// The pull request creation times the label workers judge against.
    pub(crate) fn pull_request_times(
        &self,
    ) -> std::sync::Arc<crate::labels::facts::PullRequestTimes> {
        std::sync::Arc::clone(&self.pull_request_times)
    }

    /// What a starting session-sync coordinator builds its label worker on.
    pub(crate) fn label_services(&self) -> Option<std::sync::Arc<crate::labels::LabelServices>> {
        self.label_services.clone()
    }

    /// Applies one Background AI settings event.
    ///
    /// The choice takes effect on the snapshot at once, so the control moves
    /// under the operator's hand rather than after a file write; the write
    /// itself is queued for the coordinator, because nothing that touches the
    /// disk runs under this mutex.
    pub(super) fn apply_ai_settings(&mut self, payload: AiSettingsPayload) -> bool {
        let mut changed = false;
        if let Some(observing) = payload.observing
            && self.ai_observing != observing
        {
            self.ai_observing = observing;
            changed = true;
        }
        if let Some(observing) = payload.start_observing
            && self.ai_start_observing != observing
        {
            self.ai_start_observing = observing;
            changed = true;
        }

        // A model without the provider it belongs to is not applied to
        // whichever provider happens to be selected: the event is refused and
        // says so.
        if payload.provider.is_none() && payload.model.is_some() {
            self.set_error(
                "ai_settings.model_without_provider",
                "A background AI model must name the provider it belongs to",
                false,
            );
            return true;
        }

        let mut next = self.ai_settings.clone().unwrap_or_default();
        if let Some(on) = payload.enabled {
            next.enabled = on;
        }
        if let Some(on) = payload.agent_summary {
            next.agent_summary = on;
        }
        if let Some(limit) = payload.usage_limit {
            next.usage_limit = limit;
        }
        if let Some(on) = payload.memory {
            if on && !next.memory {
                next.memory_since_unix_ms = crate::runtime::memory::now_ms();
            }
            next.memory = on;
            next.memory_told = hide_memory::MEMORY_DISCLOSURE_VERSION as u32;
            if on {
                self.bring_memory_hooks_up_to_date();
            }
        }
        let device = match self.ai_device_named(payload.device.as_deref()) {
            Ok(device) => device,
            Err(()) => return true,
        };
        let profile = payload
            .profile
            .filter(|profile| !profile.is_empty())
            .map(hide_agent_adapter::ProfileId);
        if let Some(id) = payload.provider.as_deref() {
            let Some(provider) = self.ai_provider_named(id) else {
                return true;
            };
            let item = hide_ai::Item::of(provider, profile.clone());
            match payload.model {
                _ if payload.model_auto == Some(true) => {
                    if next.fallback.iter().any(|entry| entry.item == item) {
                        next.set_fallback_model(&item, None);
                    }
                    next.clear_model(&item);
                }
                // A model names the item it is for: Runs on, or an item in
                // the fallback list, which keeps its own model. Choosing a
                // model for the item that is already selected is also
                // choosing it, which is what a first choice by model means.
                Some(model) => {
                    if next.fallback.iter().any(|entry| entry.item == item) {
                        next.set_fallback_model(&item, Some(model));
                    } else {
                        if item == next.runs_on && !next.chosen {
                            next.set_runs_on(item.clone());
                        }
                        next.set_model(&item, model);
                    }
                }
                None => {
                    if item != next.runs_on
                        || !next.chosen
                        || next.machine(&item) != device.as_deref()
                    {
                        if !self.ai_selectable(&item, device.as_deref()) {
                            self.refuse_unselectable(provider);
                            return true;
                        }
                        next.place(&item, device.clone());
                        next.set_runs_on(item);
                    }
                }
            }
        }
        if let Some(id) = payload.fallback_add.as_deref() {
            let Some(provider) = self.ai_provider_named(id) else {
                return true;
            };
            let item = hide_ai::Item::of(provider, profile.clone());
            if !self.ai_selectable(&item, device.as_deref()) {
                self.refuse_unselectable(provider);
                return true;
            }
            if let Err(refusal) = next.add_fallback(item.clone(), None) {
                let (kind, message) = match refusal {
                    hide_ai::FallbackRefusal::IsRunsOn => (
                        "ai_settings.fallback_is_runs_on",
                        "The agent Hide AI runs on is not its own fallback",
                    ),
                    hide_ai::FallbackRefusal::AlreadyListed => (
                        "ai_settings.fallback_listed",
                        "That agent is already in the fallback list",
                    ),
                };
                self.set_error(kind, message, false);
                return true;
            }
            next.place(&item, device);
        }
        if let Some(id) = payload.fallback_remove.as_deref() {
            let Some(provider) = self.ai_provider_named(id) else {
                return true;
            };
            next.remove_fallback(&hide_ai::Item::of(provider, profile));
        }
        if !self.set_ai_settings(next) && changed {
            self.ai_settings_moved();
        }
        true
    }

    /// Hide AI's settings are `next` from now: on the snapshot at once, and
    /// in the file by the coordinator, since nothing that touches the disk
    /// runs under this mutex. Answers whether they changed.
    pub(super) fn set_ai_settings(&mut self, next: hide_ai::AiSettings) -> bool {
        if self.ai_settings.as_ref() == Some(&next) {
            return false;
        }
        self.ai_settings = Some(next.clone());
        self.pending_ai_settings_save = Some(next);
        self.ai_settings_moved();
        true
    }

    fn ai_settings_moved(&mut self) {
        if !self.agent_summary() {
            self.drop_missed_backlog();
        }
        self.refresh_background_ai();
    }

    /// Whether agent labels are shown and asked of a provider (D-11): the
    /// switch is on, Hide AI is on and an agent is chosen to run on (B33,
    /// B47). A turn that is not asked is not lost: the row shows the session's
    /// own text and the label is made once this is true again.
    pub(crate) fn agent_summary(&self) -> bool {
        super::backlog::summaries_on(self.ai_settings.as_ref())
    }

    /// Whether the usage limit holds Hide AI's label requests back. It asks
    /// nothing new but takes no label already made off a row, so a pause or
    /// its end never changes what a row the operator read shows. The pause
    /// as the last refresh found it: this runs every coordinator tick, and
    /// the refresh runs on each usage read, settings change and wake that
    /// can move it.
    pub(crate) fn labels_paused(&self) -> bool {
        self.usage_pause_announced
    }

    /// Whether Hide makes any model call: Use Hide AI is on and an agent is
    /// chosen (B33, B47). Worktree names, Memory analysis and agent labels
    /// each fall back to their own non-AI behavior while this is false.
    pub(crate) fn ai_active(&self) -> bool {
        self.ai_settings
            .as_ref()
            .is_some_and(|settings| settings.enabled && settings.chosen)
    }

    /// The agent a first-run or `provider` event names, or the refusal that
    /// says Hide has no such agent.
    fn ai_provider_named(&mut self, id: &str) -> Option<hide_ai::ProviderId> {
        let provider = hide_ai::ProviderId::from_id(id);
        if provider.is_none() {
            self.set_error(
                "ai_settings.unknown_provider",
                format!("Hide has no background AI provider called {id}"),
                false,
            );
        }
        provider
    }

    /// The device a settings event places its agent on: `None` for the
    /// core's own machine, or a registered device. A device Hide does not
    /// know is refused and says so.
    fn ai_device_named(&mut self, device: Option<&str>) -> Result<Option<String>, ()> {
        let Some(device) = device.filter(|device| !device.is_empty()) else {
            return Ok(None);
        };
        if device == self.node.as_str() {
            return Ok(None);
        }
        if !self.device_registration_exists(device) {
            self.set_error(
                "ai_settings.unknown_device",
                format!("Hide has no device called {device} for Hide AI to run on"),
                false,
            );
            return Err(());
        }
        if self.keeps_own_settings(device) {
            self.set_error(
                "ai_settings.device_keeps_its_own",
                format!("{device} runs its own Hide: Hide AI there is set in its own Settings"),
                false,
            );
            return Err(());
        }
        Ok(Some(device.to_owned()))
    }

    /// Whether `device` is a machine whose Settings are its own
    /// ([`crate::model::LinkOrigin::keeps_own_settings`]).
    pub(super) fn keeps_own_settings(&self, device: &str) -> bool {
        self.link_origin(device)
            .is_some_and(crate::model::LinkOrigin::keeps_own_settings)
    }

    /// Takes Hide AI off every machine that keeps its own Settings: an item
    /// placed on a device that has since become a paired machine runs on
    /// the core's own machine again, and the file is written to say so.
    /// Called where the settings are read and where a machine is paired, so
    /// no placement on such a machine is ever held.
    pub(super) fn drop_placements_on_own_settings_machines(&mut self) -> bool {
        let Some(settings) = self.ai_settings.as_ref() else {
            return false;
        };
        let placed: Vec<hide_ai::Item> = settings
            .machines_by_item()
            .into_iter()
            .filter(|(_, device)| self.keeps_own_settings(device))
            .map(|(item, _)| item)
            .collect();
        if placed.is_empty() {
            return false;
        }
        let mut next = settings.clone();
        for item in &placed {
            next.place(item, None);
        }
        self.push_diagnostic(
            "ai_settings.placement_dropped",
            format!("items={}", placed.len()),
        );
        self.ai_settings = Some(next.clone());
        self.pending_ai_settings_save = Some(next);
        true
    }

    /// Whether the last read says `item` on `device` (`None`: the core's
    /// own machine) can be chosen (D-15): its CLI is installed there, it is
    /// signed in as the item's account, it has a backend and its call cannot
    /// change files. An item not read yet, a profile its machine does not
    /// list (B21), or one on a device that is not connected, cannot.
    fn ai_selectable(&self, item: &hide_ai::Item, device: Option<&str>) -> bool {
        self.ai_item_answer(item, device)
            .is_some_and(|(_, selectable)| selectable)
            && device.is_none_or(|device| self.linked_node(device).is_ok())
    }

    /// What the last read said of `item` on `device`: its state code and
    /// whether it can be chosen. A built-in default reads its agent's row,
    /// a profile the row's entry of it; `None` before either was read.
    fn ai_item_answer(&self, item: &hide_ai::Item, device: Option<&str>) -> Option<(&str, bool)> {
        let row = self
            .background_ai_providers
            .iter()
            .find(|row| row.id == item.provider.as_str() && row.device_id.as_deref() == device)?;
        match item.profile_id() {
            None => Some((row.state.as_str(), row.selectable)),
            Some(profile) => row
                .profile_models
                .iter()
                .find(|entry| entry.profile == profile)
                .map(|entry| (entry.state.as_str(), entry.selectable)),
        }
    }

    /// Whether `item` on the machine the settings place it answered the
    /// last read signed in.
    pub(super) fn ai_item_ready(
        &self,
        settings: &hide_ai::AiSettings,
        item: &hide_ai::Item,
    ) -> bool {
        self.ai_item_answer(item, settings.machine(item))
            .is_some_and(|(state, _)| state == "ready")
    }

    /// Whether the profile `item` names is one its machine no longer lists,
    /// or the machine keeps no profiles at all (PRD agent-profiles-phase2
    /// B6, B21): the item stays in the order, dimmed, and the router passes
    /// over it. A built-in default, or a machine whose list was not read
    /// yet, is never called missing.
    fn ai_profile_missing(&self, settings: &hide_ai::AiSettings, item: &hide_ai::Item) -> bool {
        let Some(profile) = item.profile_id() else {
            return false;
        };
        let machine = settings.machine(item).unwrap_or(self.node.as_str());
        let Some(profiles) = self.machine_profiles(machine) else {
            return false;
        };
        profiles.state == crate::model::ProfilesState::Unsupported
            || !profiles.profiles.iter().any(|listed| {
                listed.id == profile
                    && hide_ai::ProviderId::for_agent(&listed.kind) == Some(item.provider)
            })
    }

    /// The agents to ask whether they are signed in on `machine` while
    /// nobody has chosen (D-18, D-27): those switched on in its kit and
    /// installed, only while Hide AI is on and nothing is chosen.
    fn ai_selecting(&self, machine: &str) -> std::collections::BTreeSet<hide_ai::ProviderId> {
        let settings = self.ai_settings.clone().unwrap_or_default();
        if self.ai_settings.is_none() || !settings.enabled || settings.chosen {
            return std::collections::BTreeSet::new();
        }
        self.kit_state(machine)
            .agents
            .iter()
            .filter(|row| {
                row.enabled && !matches!(row.availability, hide_kit::Availability::NotInstalled)
            })
            .filter_map(|row| hide_ai::ProviderId::for_agent(&row.id))
            .collect()
    }

    /// The kit's own answer to "is this agent's program on `machine`"; none
    /// until it has read, so no agent is called missing from no reading.
    fn ai_cli_found(
        &self,
        machine: &str,
    ) -> Option<std::collections::BTreeSet<hide_ai::ProviderId>> {
        let kit = self.kit_state(machine);
        (!kit.agents.is_empty()).then(|| {
            kit.agents
                .iter()
                .filter(|row| !matches!(row.availability, hide_kit::Availability::NotInstalled))
                .filter_map(|row| hide_ai::ProviderId::for_agent(&row.id))
                .collect()
        })
    }

    /// The registered devices whose link is up now, in their registered
    /// order: the ones Hide AI's read asks, and a first run may choose from.
    /// A paired machine is none of them: it keeps its own Settings, so its
    /// agents are never read or offered for this core's Hide AI.
    pub(super) fn ai_connected_devices(&self) -> Vec<String> {
        self.snapshot
            .ui_state
            .device_registrations
            .iter()
            .filter(|registration| !registration.origin.keeps_own_settings())
            .map(|registration| registration.id.clone())
            .filter(|device| device != self.node.as_str() && self.linked_node(device).is_ok())
            .collect()
    }

    fn refuse_unselectable(&mut self, provider: hide_ai::ProviderId) {
        self.set_error(
            "ai_settings.provider_not_selectable",
            format!(
                "{} cannot be chosen for Hide AI: it is not installed, not signed in, or cannot be asked without risk to files",
                provider.label()
            ),
            false,
        );
    }

    /// What the provider probe should ask, and whether it should ask at all.
    ///
    /// An empty answer while the tab is off screen, every list was read and an
    /// agent is chosen is intentional, the same way an empty disk request is:
    /// an idle Hide must never start a provider process. With nobody chosen it asks only the
    /// agents that are switched on, for their sign-in, so the first one that
    /// is signed in can be chosen by itself (D-18, D-27).
    pub fn ai_request(&self) -> crate::ai::AiRequest {
        let settings = self.ai_settings.clone().unwrap_or_default();
        crate::ai::AiRequest {
            observing: self.ai_observing
                || self.ai_start_observing
                || self.ai_catalog_read_pending(),
            models: settings.default_models(),
            selecting: self.ai_selecting(self.node.as_str()),
            cli_found: self.ai_cli_found(self.node.as_str()),
            devices: self
                .ai_connected_devices()
                .into_iter()
                .map(|device| crate::ai::DeviceAsk {
                    selecting: self.ai_selecting(&device),
                    cli_found: self.ai_cli_found(&device),
                    items: self.ai_items(&device),
                    id: device,
                })
                .collect(),
            items: self.ai_items(self.node.as_str()),
        }
    }

    /// The profiles of `machine` whose model lists and sign-in are read
    /// beside their agents' (PRD agent-profiles-phase2 D-07, D-09): each a
    /// start may take, of an agent Hide AI has a provider for, in the
    /// machine's list order, asked for the model Hide AI would ask it for.
    pub(super) fn ai_items(&self, machine: &str) -> Vec<crate::ai::ItemAsk> {
        let settings = self.ai_settings.clone().unwrap_or_default();
        self.machine_profiles(machine)
            .map(|profiles| {
                profiles
                    .profiles
                    .iter()
                    .filter(|profile| profile.startable)
                    .filter_map(|profile| {
                        let provider = hide_ai::ProviderId::for_agent(
                            hide_agent_adapter::runtime_kind(&profile.kind),
                        )?;
                        let id = hide_agent_adapter::ProfileId(profile.id.clone());
                        let item = hide_ai::Item::of(provider, Some(id.clone()));
                        Some(crate::ai::ItemAsk {
                            provider,
                            profile: id,
                            version: profile.version,
                            model: settings.effective_model(&item).to_owned(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Follows a machine's profile list: what the routers ask and park by,
    /// and which items of the order name a profile that is gone.
    pub(super) fn refresh_ai_items(&mut self) {
        if self.refresh_ai_profiles() {
            // A router that asks a profile that moved is let go where it
            // runs, so its backend is released off this lock; a Memory pass
            // that asks one stops, as a settings change stops it (B21).
            if let Some(services) = &self.label_services {
                services.analyzer.profiles_moved();
            }
            self.memory_ai_profiles_moved();
        }
        let settings = self.ai_settings.clone().unwrap_or_default();
        let (runs_on, fallback) = self.ai_missing(&settings);
        let snapshot = &mut self.snapshot.status.background_ai;
        snapshot.profile_missing = runs_on;
        for (entry, missing) in snapshot.fallback.iter_mut().zip(fallback) {
            entry.profile_missing = missing;
        }
    }

    /// Whether Runs on, and each fallback entry in order, names a profile
    /// its machine no longer lists.
    fn ai_missing(&self, settings: &hide_ai::AiSettings) -> (bool, Vec<bool>) {
        (
            settings.chosen && self.ai_profile_missing(settings, &settings.runs_on),
            settings
                .fallback
                .iter()
                .map(|entry| self.ai_profile_missing(settings, &entry.item))
                .collect(),
        )
    }

    /// Brings what each machine lists of its profiles up to date for the
    /// routers (`crate::ai::ItemProfiles`, B21, D-07): every profile item
    /// with its version, and the account it runs in when that is an account
    /// of its own, which items of that account share a usage limit's park
    /// by. Says whether anything changed.
    fn refresh_ai_profiles(&self) -> bool {
        let profiles = self
            .kit_states
            .iter()
            .filter_map(|(machine, kit)| Some((machine, kit.profiles.as_ref()?)))
            .flat_map(|(machine, profiles)| {
                let machine = (machine != self.node.as_str()).then(|| machine.clone());
                profiles.profiles.iter().filter_map(move |profile| {
                    let provider = hide_ai::ProviderId::for_agent(
                        hide_agent_adapter::runtime_kind(&profile.kind),
                    )?;
                    let item = hide_ai::Item::of(
                        provider,
                        Some(hide_agent_adapter::ProfileId(profile.id.clone())),
                    );
                    let listed = crate::ai::ItemProfile {
                        version: profile.version,
                        account: profile.account_key.clone().filter(|key| !key.is_default()),
                    };
                    (!item.is_default()).then(|| ((machine.clone(), item), listed))
                })
            })
            .collect();
        self.ai_profiles.set(profiles)
    }

    /// The profile cell every Hide AI router reads.
    pub(crate) fn ai_profiles(&self) -> Arc<crate::ai::ItemProfiles> {
        Arc::clone(&self.ai_profiles)
    }

    /// Whether one read of the model lists is owed, with no screen asking: a
    /// list no read has asked yet, once the kit is done with the agents' files
    /// ([`Self::kit_holds_agent_files`]), or a read asked for and not landed
    /// since. It observes the providers as the start panel does, and only
    /// until that read.
    pub(crate) fn ai_catalog_read_pending(&self) -> bool {
        self.ai_catalog_read_asked == Some(self.ai_reads)
            || self.model_lists_unread() && !self.kit_holds_agent_files()
    }

    /// Asks for one more read of the sign-ins and the model lists, already
    /// read ones too; the next read that lands answers it.
    pub(crate) fn ask_ai_catalog_read(&mut self) {
        self.ai_catalog_read_asked = Some(self.ai_reads);
    }

    /// Whether the Settings agents tab is on screen. The Background AI group
    /// reports its own appearance through `ai_settings.observing`, and the
    /// hook diagnosis shares that tab, so the one flag answers for both
    /// readers that only work while the operator is looking.
    pub(crate) fn settings_observed(&self) -> bool {
        self.ai_observing
    }

    /// Hands a queued settings write to the caller that can perform it.
    pub(crate) fn take_ai_settings_save(&mut self) -> Option<hide_ai::AiSettings> {
        self.pending_ai_settings_save.take()
    }

    /// Stores the choice the coordinator read from the settings file, and
    /// whether reading it failed.
    ///
    /// A failed read is not taken as the defaults in silence: the defaults
    /// are used and the reason travels to the screen with them.
    pub(crate) fn ingest_ai_settings(
        &mut self,
        settings: hide_ai::AiSettings,
        unavailable_reason: Option<String>,
    ) -> bool {
        let same = self.ai_settings.as_ref() == Some(&settings)
            && self.snapshot.status.background_ai.unavailable_reason == unavailable_reason;
        if same {
            return false;
        }
        self.ai_settings = Some(settings);
        self.snapshot.status.background_ai.unavailable_reason = unavailable_reason;
        self.drop_placements_on_own_settings_machines();
        self.refresh_background_ai();
        true
    }

    /// Stores what the providers answered.
    pub(crate) fn ingest_background_ai(
        &mut self,
        read: crate::model::BackgroundAiSnapshot,
    ) -> bool {
        // Counted before anything else, so a read that changed nothing still
        // ends the catalog's wait for it.
        self.ai_reads = self.ai_reads.wrapping_add(1);
        // A read that asked only the agents being selected from knows
        // nothing of the others: their rows stay as they were.
        let mut providers = if self.background_ai_providers.is_empty() {
            crate::model::BackgroundAiSnapshot::unread().providers
        } else {
            self.background_ai_providers.clone()
        };
        for row in read.providers {
            if row.state == "unread" {
                continue;
            }
            match providers
                .iter_mut()
                .find(|old| old.id == row.id && old.device_id == row.device_id)
            {
                Some(old) => *old = kept_lists(row, old),
                // A device's rows arrive with its first read.
                None if row.device_id.is_some() => providers.push(row),
                None => {}
            }
        }
        let selected = self.choose_first_run_provider(&providers);
        if self.background_ai_providers == providers && !selected {
            return false;
        }
        self.background_ai_providers = providers;
        self.refresh_background_ai();
        true
    }

    /// The first run's choice (D-18, D-27): while nobody has chosen, the first
    /// agent of the fixed order that is switched on in this Mac's kit and
    /// signed in becomes Runs on, with its default model, and the choice is
    /// stored. Only once every such agent here has answered and none is
    /// signed in is the first one signed in on a connected device chosen, in
    /// the devices' registered order (PRD wsl-device B11). A stored choice is
    /// never replaced, and with no agent signed in nothing is chosen and Hide
    /// features run without a model (B47).
    fn choose_first_run_provider(
        &mut self,
        providers: &[crate::model::BackgroundAiProviderSnapshot],
    ) -> bool {
        let Some(settings) = self.ai_settings.as_ref() else {
            return false;
        };
        if settings.chosen || !settings.enabled {
            return false;
        }
        let on = |machine: &str| {
            self.ai_cli_found(machine)
                .map(|_| self.ai_selecting(machine))
        };
        let here = first_run_ready(providers, None, on(self.node.as_str()).as_ref());
        let chosen = match here {
            FirstRun::Ready(provider) => Some((provider, None)),
            FirstRun::Waiting => None,
            FirstRun::NoneReady => self.ai_connected_devices().into_iter().find_map(|device| {
                match first_run_ready(providers, Some(&device), on(&device).as_ref()) {
                    FirstRun::Ready(provider) => Some((provider, Some(device))),
                    FirstRun::Waiting | FirstRun::NoneReady => None,
                }
            }),
        };
        let Some((provider, device)) = chosen else {
            return false;
        };
        let mut next = settings.clone();
        let item = hide_ai::Item::agent(provider);
        next.place(&item, device);
        next.set_runs_on(item);
        self.ai_settings = Some(next.clone());
        self.pending_ai_settings_save = Some(next);
        true
    }

    /// Reports a settings write that did not happen, so a choice the operator
    /// made and the file on disk cannot silently disagree.
    pub(crate) fn report_ai_settings_failure(&mut self, reason: String) -> bool {
        if self
            .snapshot
            .status
            .background_ai
            .unavailable_reason
            .as_deref()
            == Some(reason.as_str())
        {
            return false;
        }
        self.snapshot.status.background_ai.unavailable_reason = Some(reason);
        true
    }

    /// Rebuilds the Background AI section from the choice and the last
    /// provider answers. The model each row reports is the configured one,
    /// which is what the probe was run with.
    pub(super) fn refresh_background_ai(&mut self) {
        let settings = self.ai_settings.clone().unwrap_or_default();
        self.memory_ai_settings_changed(&settings);
        // A thread is titled by Hide AI only while its summaries are on.
        self.desk_titles_follow_summaries();
        // Whether the sessions' open questions are asked follows summaries.
        self.plans.asks_edit += 1;
        self.refresh_plan_reviews();
        let mut providers = if self.background_ai_providers.is_empty() {
            crate::model::BackgroundAiSnapshot::unread().providers
        } else {
            self.background_ai_providers.clone()
        };
        for row in &mut providers {
            if let Some(provider) = hide_ai::ProviderId::from_id(&row.id) {
                row.model = settings
                    .effective_model(&hide_ai::Item::agent(provider))
                    .to_owned();
            }
        }
        let connected = self.ai_connected_devices();
        providers.retain(|row| {
            row.device_id
                .as_ref()
                .is_none_or(|device| connected.contains(device))
        });
        // An agent placed on a device has a row whatever its link: one the
        // read has not reached yet, or one that cannot answer while its
        // device is not connected, which is not woken for it (B13).
        for item in settings.order() {
            let Some(device) = settings.machine(&item) else {
                continue;
            };
            let provider = item.provider;
            if providers
                .iter()
                .any(|row| row.id == provider.as_str() && row.device_id.as_deref() == Some(device))
            {
                continue;
            }
            let mut row = crate::model::BackgroundAiProviderSnapshot::unread(provider);
            row.device_id = Some(device.to_owned());
            row.model = settings
                .effective_model(&hide_ai::Item::agent(provider))
                .to_owned();
            if !connected.iter().any(|connected| connected == device) {
                row.state = "unavailable".to_owned();
                row.headline = "Cannot answer".to_owned();
                row.message = Some("device_not_connected".to_owned());
            }
            providers.push(row);
        }
        let runs_on = &settings.runs_on;
        let (runs_on_missing, fallback_missing) = self.ai_missing(&settings);
        let fallback = settings
            .fallback
            .iter()
            .zip(fallback_missing)
            .map(
                |(entry, profile_missing)| crate::model::BackgroundAiFallbackSnapshot {
                    provider: entry.item.provider.as_str().to_owned(),
                    profile: entry.item.profile_id().map(str::to_owned),
                    profile_missing,
                    device: settings.machine(&entry.item).map(str::to_owned),
                    model: settings.effective_model(&entry.item).to_owned(),
                },
            )
            .collect();
        let memory_notice = self.memory_notice_due();
        let snapshot = &mut self.snapshot.status.background_ai;
        snapshot.enabled = settings.enabled;
        snapshot.memory = settings.memory;
        snapshot.memory_notice = memory_notice;
        snapshot.model_picked = settings.picked_model(runs_on);
        snapshot.chosen = settings.chosen;
        snapshot.provider = settings
            .chosen
            .then(|| runs_on.provider.as_str().to_owned());
        snapshot.profile = settings
            .chosen
            .then(|| runs_on.profile_id().map(str::to_owned))
            .flatten();
        snapshot.profile_missing = runs_on_missing;
        snapshot.model = settings.effective_model(runs_on).to_owned();
        snapshot.device = settings
            .chosen
            .then(|| settings.machine(runs_on).map(str::to_owned))
            .flatten();
        snapshot.agent_summary = settings.agent_summary;
        snapshot.fallback = fallback;
        snapshot.providers = providers;
        // The figures and the refusal read the rows just stored.
        self.refresh_usage_limit();
        let refusal = self.ai_refusal(&settings);
        self.snapshot.status.background_ai.refusal = refusal;
        // Desk's bar says each agent's sign-in as these rows do (PRD Desk
        // D-81).
        self.desk_catalog_moved();
    }

    /// What the label analyzer last found about Runs on (B41, B42): shown
    /// only while it is the chosen agent that cannot answer.
    fn ai_refusal(
        &self,
        settings: &hide_ai::AiSettings,
    ) -> Option<crate::model::BackgroundAiRefusalSnapshot> {
        if !settings.chosen || !settings.enabled {
            return None;
        }
        // Every agent past the limit is what the screen must say, whatever the
        // analyzer last recorded: labels are not asked while it holds, so that
        // record is not refreshed.
        if self.usage_pause_announced
            && let Some(refusal) = self.usage_refusal(settings)
        {
            return Some(refusal);
        }
        let standing = self
            .label_services
            .as_ref()
            .and_then(|services| services.standing.current())
            .filter(|standing| standing.selected == settings.runs_on);
        let Some(standing) = standing else {
            // Nothing is wrong with Runs on except, maybe, the usage limit.
            return self.usage_refusal(settings);
        };
        // The analyzer's record is as old as its last job: an agent it named
        // as answering that is past the limit now does not answer.
        let using = standing.using.filter(|using| {
            self.usage_gate()
                .past_limit(using, unix_milliseconds())
                .is_none()
        });
        Some(crate::model::BackgroundAiRefusalSnapshot {
            provider: standing.selected.provider.as_str().to_owned(),
            profile: standing.selected.profile_id().map(str::to_owned),
            reason: standing.reason.to_owned(),
            retry_at_ms: standing.retry_at_ms,
            using: using
                .as_ref()
                .map(|using| using.provider.as_str().to_owned()),
            using_profile: using
                .as_ref()
                .and_then(hide_ai::Item::profile_id)
                .map(str::to_owned),
            used_percent: None,
            limit: None,
        })
    }

    /// Republishes the refusal when the analyzer's standing moved since the
    /// snapshot last said. One mutex read per coordinator wake, no provider.
    pub(crate) fn refresh_ai_standing(&mut self) -> bool {
        let settings = self.ai_settings.clone().unwrap_or_default();
        // A window that reset or a figure that crossed the limit moves these
        // with the clock, not with a usage read.
        let figures = self.refresh_usage_limit();
        let next = self.ai_refusal(&settings);
        if self.snapshot.status.background_ai.refusal == next {
            return figures;
        }
        self.snapshot.status.background_ai.refusal = next;
        true
    }

    pub(crate) fn ingest_hook_diagnosis(
        &mut self,
        mut diagnosis: hide_agent_hooks::Diagnosis,
    ) -> bool {
        // The files cannot say an agent was switched off; this Mac's kit
        // can, so a hook absent on purpose reads Off and not "not installed".
        for runtime in &mut diagnosis.runtimes {
            let agent = runtime.runtime.id();
            let off = self
                .kit_state(self.node.as_str())
                .agents
                .iter()
                .any(|row| row.id == agent && !row.enabled);
            if off && matches!(runtime.status, hide_agent_hooks::HookStatus::NotInstalled) {
                runtime.status = hide_agent_hooks::HookStatus::Off;
            }
        }
        if self.hook_diagnosis.as_ref() == Some(&diagnosis) {
            return false;
        }
        // A records folder the diagnosis could not resolve is kept as its
        // own reason rather than read as "no failure on record": the operator
        // can act on it only if the diagnostic log says so (engineering
        // rules 4 and 10).
        if let Some(error) = &diagnosis.records_error {
            crate::diagnostic!(serde_json::json!({
                "component": "agent_hooks",
                "kind": "records.unreadable",
                "node": self.node.as_str(),
                "cause": error,
            }));
        }
        self.hook_diagnosis = Some(diagnosis);
        self.sync_pane_lineage();
        self.enable_memory_after_hook_update();
        self.sync_project_memory();
        true
    }

    /// Steps one text scale by a direction the shell sent, or names the
    /// direction it could not read and answers `None`.
    pub(super) fn stepped_text_scale(&mut self, current: f32, direction: &str) -> Option<f32> {
        match direction {
            "in" => Some(clamp_pane_text_scale(current + PANE_TEXT_SCALE_STEP)),
            "out" => Some(clamp_pane_text_scale(current - PANE_TEXT_SCALE_STEP)),
            "reset" => Some(DEFAULT_PANE_TEXT_SCALE),
            other => {
                self.set_error(
                    "pane.text_scale_unknown_direction",
                    format!("{other} is not a text scale direction; expected in, out, or reset"),
                    true,
                );
                None
            }
        }
    }

    /// Saves the current UI state and surfaces a write failure instead of
    /// dropping it.
    /// Writes the operator's UI state and the pane sizes the next launch
    /// attaches with. The sizes are not part of the UI state the shell draws,
    /// so they are collected here rather than carried on the snapshot.
    pub(super) fn write_ui_state(&mut self) -> Result<(), String> {
        let Some(context) = self.worker_context.clone() else {
            // Standalone runtimes have no shared mutex or worker context.
            let state = self.ui_state_to_save();
            let after = std::mem::take(&mut self.after_state_save);
            let naming_round = self.device_naming_round;
            let result = persistence::save(
                &self.state_path,
                &state,
                &self
                    .terminal_sizes
                    .iter()
                    .map(|(id, size)| (id.clone(), *size))
                    .collect(),
            );
            self.acknowledge_session_save(&state, result.is_ok());
            self.run_after_save(after, result.is_ok());
            self.ingest_dormant_saved(&state.agent_sleep, result.is_ok());
            self.ingest_archive_saved(&state.session_archive, result.is_ok());
            self.acknowledge_project_settings_save(&state, result.is_ok());
            self.acknowledge_device_naming(&state, naming_round, result.is_ok());
            self.acknowledge_device_switch(&state, result.is_ok());
            self.acknowledge_home_rename(&state, result.is_ok());
            return result;
        };
        self.state_save_pending = true;
        if self.state_save_active {
            return Ok(());
        }
        self.state_save_active = true;
        match Resident::spawn("hide-state-save", move || {
            let Some(runtime) = context.runtime.upgrade() else {
                return;
            };
            loop {
                let (path, state, after, naming_round, sizes) = {
                    let mut guard = runtime.lock().unwrap_or_else(|e| e.into_inner());
                    if !guard.state_save_pending {
                        guard.state_save_active = false;
                        return;
                    }
                    guard.state_save_pending = false;
                    // The naming round and the work that waits for this
                    // save are taken with the state it saves.
                    (
                        guard.state_path.clone(),
                        guard.ui_state_to_save(),
                        std::mem::take(&mut guard.after_state_save),
                        guard.device_naming_round,
                        guard
                            .terminal_sizes
                            .iter()
                            .map(|(id, size)| (id.clone(), *size))
                            .collect(),
                    )
                };
                // The existing save function serializes and writes outside the
                // runtime mutex. One pending flag coalesces newer UI state.
                // A save that panics failed like any other, so what waits
                // for it is told.
                let result = crate::recover::caught(|| persistence::save(&path, &state, &sizes))
                    .unwrap_or_else(|_| Err("UI state save panicked".to_owned()));
                let changed = {
                    let mut guard = runtime.lock().unwrap_or_else(|e| e.into_inner());
                    let resolution = state.resolved_sessions.iter().any(|(pane, record)| {
                        guard.pending_session_resolutions.get(pane) == Some(record)
                    });
                    let resolving = resolution
                        || guard.pending_revisit.iter().any(|(pane, pending)| {
                            state.revisit_sessions.get(pane) == pending.as_ref()
                        });
                    let resolved_changed = guard.acknowledge_session_save(&state, result.is_ok());
                    guard.run_after_save(after, result.is_ok());
                    let archive_changed =
                        guard.ingest_archive_saved(&state.session_archive, result.is_ok());
                    let dormant_changed = guard
                        .ingest_dormant_saved(&state.agent_sleep, result.is_ok())
                        | archive_changed;
                    let settings_changed =
                        guard.acknowledge_project_settings_save(&state, result.is_ok());
                    let naming_changed =
                        guard.acknowledge_device_naming(&state, naming_round, result.is_ok())
                            | guard.acknowledge_device_switch(&state, result.is_ok());
                    guard.acknowledge_home_rename(&state, result.is_ok());
                    if let Err(message) = &result {
                        if settings_changed {
                            guard.push_diagnostic("project_settings.save_failed", message.clone());
                        } else if resolving && !dormant_changed {
                            guard.push_diagnostic(
                                if resolution {
                                    "session.resolve.save_failed"
                                } else {
                                    "revisit.save_failed"
                                },
                                message.clone(),
                            );
                        } else if archive_changed {
                            // The archive said what the failed save left
                            // closed and open; that notice stays.
                            guard.push_diagnostic("ui_state.save_failed", message.clone());
                        } else {
                            guard.set_error("ui_state.save_failed", message.clone(), true);
                        }
                    }
                    resolved_changed
                        || dormant_changed
                        || settings_changed
                        || naming_changed
                        || result.is_err()
                };
                if changed {
                    context.notifier.notify();
                }
            }
        }) {
            Ok(worker) => {
                self.state_save_worker = Some(worker);
                Ok(())
            }
            Err(error) => {
                self.state_save_active = false;
                let after = std::mem::take(&mut self.after_state_save);
                self.run_after_save(after, false);
                Err(format!("UI state save worker could not start: {error}"))
            }
        }
    }

    pub(super) fn persist_ui_state(&mut self) {
        // A pending retirement of an old Home is asked as soon as it can be.
        self.request_home_retirements();
        // ...and when a machine's protections follow it (PRD agent-guardrails B11).
        self.refresh_guardrail_policies();
        if let Err(message) = self.write_ui_state() {
            self.set_error("ui_state.save_failed", message, true);
        }
    }

    /// Saves the state and runs `work` once the disk holds it as it is now,
    /// or once that save failed, which `work` is told. It is the one way to
    /// end a program only after what brings it back is on disk: the engine
    /// forgets an ended program in a file and on a thread of its own, so a
    /// daemon that dies between the two writes finds it in neither. `work`
    /// runs under the runtime lock, as every answer of a save does.
    pub(super) fn after_saved(&mut self, work: impl FnOnce(&mut Self, bool) + Send + 'static) {
        self.after_state_save.push(Box::new(work));
        self.persist_ui_state();
    }

    /// [`Self::after_saved`] for a worker, which waits for the answer off the
    /// lock and for at most `latest_file::DISK_WAIT`: whether the disk holds
    /// the state as it is now.
    pub(crate) fn state_saved(&mut self) -> std::sync::mpsc::Receiver<bool> {
        let (answer, saved) = std::sync::mpsc::channel();
        self.after_saved(move |_, on_disk| {
            // The worker may have stopped waiting.
            let _ = answer.send(on_disk);
        });
        saved
    }

    fn run_after_save(&mut self, after: Vec<super::AfterStateSave>, saved: bool) {
        for work in after {
            work(self, saved);
        }
    }

    /// A native-file fork is bound to its admitted intent and source session.
    /// Ordinary activity changes do not replace that execution.
    /// The worker checks this without doing file I/O under Runtime.
    pub(crate) fn fork_request_is_current(
        &self,
        request: &ForkRequest,
        engine: &crate::engine::SharedEngine,
    ) -> bool {
        request.connection_generation == self.live_generation
            && self
                .live
                .as_ref()
                .is_some_and(|live| crate::engine::same_engine(&live.engine, engine))
            // A later press for the same pane/session cannot authorize this
            // worker: each admitted fork has its own name.
            && self
                .forks_in_flight
                .get(&request.parent_pane_id)
                .is_some_and(|pending| pending.name == request.name)
            && self.snapshot.navigator.agents.iter().any(|agent| {
                agent.pane_id == request.parent_pane_id
                    && hide_agent_adapter::canonical_kind(&agent.agent_kind) == request.agent
                    && agent.session_id.as_deref() == Some(request.session_id.as_str())
                    && agent.row_facts.is_some()
                    && agent
                        .row_facts
                        .as_ref()
                        .and_then(|facts| facts.native_reference.as_ref())
                        == request.source_reference.as_ref()
            })
            && self
                .snapshot
                .navigator
                .workspaces
                .iter()
                .flat_map(|workspace| &workspace.checkouts)
                .flat_map(|checkout| &checkout.tabs)
                .flat_map(|tab| &tab.panes)
                .any(|pane| {
                    pane.id == request.parent_pane_id
                        && Some(pane.cwd.as_str()) == request.cwd.as_deref()
                })
    }

    /// The engine made the fork's pane, in its own tab (`Fork agent`) or beside
    /// the source (`Fork agent to the side`). The keyboard goes to it now, as
    /// to a starting agent tab, unless the operator chose a view after the
    /// press: that is where they are, and the fork waits where it was put
    /// (B5, D-10). Keys typed meanwhile wait for the agent's start either way.
    pub fn ingest_fork_pane(
        &mut self,
        source_pane_id: &str,
        tab_id: Option<&str>,
        pane_id: &str,
    ) -> bool {
        let (changed, read) = self
            .change_look(|runtime| runtime.ingest_fork_pane_steps(source_pane_id, tab_id, pane_id));
        changed || read
    }

    /// The steps of `ingest_fork_pane`, which runs them as one selection (`look.rs`).
    fn ingest_fork_pane_steps(
        &mut self,
        source_pane_id: &str,
        tab_id: Option<&str>,
        pane_id: &str,
    ) -> bool {
        let Some(pending) = self.forks_in_flight.get_mut(source_pane_id) else {
            return false;
        };
        // A pane the replaced engine made is not one this connection can place
        // or focus; the worker's own checks end that fork.
        if pending.generation != self.live_generation {
            self.push_diagnostic(
                "pane.fork.connection_changed",
                format!("The engine was replaced while {source_pane_id} was being forked"),
            );
            return false;
        }
        pending.tab_id = tab_id.map(str::to_owned);
        pending.pane_id = Some(pane_id.to_owned());
        let (issued_serial, press, tab_label, fork_origin, screen) = (
            pending.issued_serial,
            pending.press,
            pending.tab_label.clone(),
            pending.origin,
            pending.screen.clone(),
        );
        // Another fork's own focus is not the operator choosing a view: it
        // supersedes this one only when it was pressed later, or when the
        // operator chose a view after this press and before that focus.
        let chosen_since = match self
            .fork_focus
            .filter(|focus| focus.intent_serial == self.last_view_intent_serial)
        {
            Some(focus) => focus.press > press || focus.prior_intent_serial > issued_serial,
            None => self.last_view_intent_serial > issued_serial,
        };
        let source_workspace_id = self
            .layout_holding_pane(source_pane_id)
            .map(|layout| layout.workspace_id.clone());
        let checkout_path = tab_id.and_then(|tab_id| self.place_fork_tab(source_pane_id, tab_id));
        // The fork's pane is drawn from the engine's answer, its own tab as a
        // created tab is and a split as a split Hide asked for is, so its
        // checkout holds it before the engine's layout lists it
        // (`created_pane_place`). A device's pane is drawn by that device.
        if !crate::address::is_device_scoped(source_pane_id) {
            match (tab_id, checkout_path.as_deref(), source_workspace_id) {
                (Some(tab_id), Some(path), Some(workspace_id)) => {
                    self.draw_created_tab(super::drawn_ahead::ProvisionalTab {
                        workspace_id: Some(workspace_id),
                        opened: None,
                        tab_id: tab_id.to_owned(),
                        pane_id: pane_id.to_owned(),
                        cwd: path.to_owned(),
                        label: tab_label.unwrap_or_default(),
                        timing_id: None,
                        recorded_at_unix_ms: unix_milliseconds(),
                    });
                }
                (None, ..) => self.draw_answered_split(source_pane_id, pane_id),
                _ => {}
            }
        }
        let origin = super::terminal_input::InputOrigin::Fork(source_pane_id.to_owned());
        // Only the operator's own press brings the fork forward with the
        // keyboard; any other caller's fork waits where it was put (#1271).
        if fork_origin != super::events::ForkOrigin::Operator {
            self.hold_background_fork_input(&origin, press, pane_id);
            return true;
        }
        // A tab the Agent area has no room for waits in the strip, as a new
        // tab does, and is not where the operator's keys go.
        let waiting = tab_id
            .zip(checkout_path.as_deref())
            .is_some_and(|(tab_id, path)| !self.agent_can_show_created(path, tab_id));
        if chosen_since || waiting {
            self.push_diagnostic(
                "pane.fork.focus_superseded",
                if waiting {
                    format!("The Agent area has no room to show the fork of {source_pane_id}; it waits in the strip")
                } else {
                    format!("A view was chosen after {source_pane_id} was forked; the fork waits where it was put")
                },
            );
            self.hold_background_fork_input(&origin, press, pane_id);
            return true;
        }
        let prior_intent_serial = self.last_view_intent_serial;
        self.on_screen(screen, |runtime| {
            runtime.focus_pane(pane_id.to_owned(), PaneFocusOrigin::Operator, None);
        });
        // A focus the core refused (a waiting tab, a closing pane) moved
        // nothing: the fork does not hold the keys or count as a move.
        if self.snapshot.focused.pane_id.as_deref() != Some(pane_id) {
            self.hold_background_fork_input(&origin, press, pane_id);
            return true;
        }
        if let Some(pending) = self.forks_in_flight.get_mut(source_pane_id) {
            pending.focused = Some(pane_id.to_owned());
        }
        // Every client's keys wait on the node while the agent starts.
        self.hold_input_request_for(&origin, pane_id);
        self.fork_focus = Some(ForkFocus {
            intent_serial: self.last_view_intent_serial,
            prior_intent_serial,
            press,
        });
        true
    }

    fn hold_background_fork_input(
        &mut self,
        origin: &super::terminal_input::InputOrigin,
        press: u64,
        pane_id: &str,
    ) {
        // Keys from the abandoned press stay discarded, but later clients
        // addressing the pane still wait for its agent.
        self.discard_input_request(origin, "not_shown");
        self.input_requests.open(
            &format!("fork-hold-{press}"),
            origin.clone(),
            std::time::Instant::now(),
        );
        self.hold_input_request_for(origin, pane_id);
    }

    /// `Fork agent`'s tab goes right of the source's tab in the source's Agent
    /// area. A source tab that has closed meanwhile leaves the new tab where a
    /// new tab goes (PRD fork-operator-root B2). Returns the checkout the tab
    /// belongs to, unknown once the source's tab has closed.
    fn place_fork_tab(&mut self, source_pane_id: &str, tab_id: &str) -> Option<String> {
        let (checkout_path, source_tab) = self
            .snapshot
            .navigator
            .workspaces
            .iter()
            .flat_map(|workspace| &workspace.checkouts)
            .find_map(|checkout| {
                let tab = checkout
                    .tabs
                    .iter()
                    .find(|tab| tab.panes.iter().any(|pane| pane.id == source_pane_id))?;
                Some((checkout.path.clone(), tab.id.clone()?))
            })?;
        // The pane is born in the source's folder, which can sit below the
        // checkout; the tab is the checkout's (`record_created_tab_checkout`).
        self.record_created_tab_checkout(tab_id, &checkout_path);
        let placement_capacity = self.agent_placement_capacity(None);
        let Some(store) = self.workspace_views.as_mut() else {
            return Some(checkout_path);
        };
        let key = (self.node.as_str().to_owned(), checkout_path.clone());
        let Some((group, area, index)) = store.views.get(&key.0, &key.1).and_then(|view| {
            let group = view.agent_tab_group(&source_tab)?;
            let area = view.group_layout(group)?.tree.area_of(&source_tab)?;
            let index = area.displays.iter().position(|tab| tab.id == source_tab)?;
            Some((group.map(str::to_owned), area.id.clone(), index + 1))
        }) else {
            return Some(checkout_path);
        };
        let view = store.views.entry(&key.0, &key.1);
        if view.agent_tab_group(tab_id).is_some() {
            let selected = view.agent_groups.selected.clone();
            let result = view.move_agent_to_group(tab_id, group.as_deref(), unix_milliseconds());
            view.agent_groups.selected = selected;
            if let Err(error) = result {
                self.push_diagnostic("agent_group.fork_placement_failed", format!("{error:?}"));
                return Some(checkout_path);
            }
        }
        let layout = view
            .group_layout_mut(group.as_deref())
            .expect("source group exists");
        // The engine's session can carry the tab before this answer does; the
        // reconcile appended it then, and it moves next to its source now.
        if layout.tree.display(tab_id).is_some() {
            let stamp = layout.tree.next_stamp(unix_milliseconds());
            match layout.tree.move_display(tab_id, &area, index, stamp) {
                Ok(true) => self.persist_workspace_views(),
                Ok(false) => {}
                Err(error) => self.push_diagnostic(
                    "agent_layout.reconcile_refused",
                    format!("Forked tab {tab_id}: {error:?}"),
                ),
            }
            return Some(checkout_path);
        }
        if !placement_capacity && !store.agent_placements.contains_key(tab_id) {
            self.push_diagnostic(
                "agent_layout.placement_limit",
                "Too many pending Agent tab placements",
            );
            return Some(checkout_path);
        }
        store
            .agent_placements
            .insert(tab_id.to_owned(), (key, group, area, Some(index)));
        Some(checkout_path)
    }

    /// Readiness affects held keys only. A slow or unreadable agent keeps
    /// its successful fork and pane; the node reports actual lost bytes. A
    /// fork whose agent asks the person something lets them go too: they were
    /// typed for the chat, and the answer goes to the pane as it is typed.
    pub(crate) fn discard_fork_input(&mut self, parent_pane_id: &str) {
        let origin = super::terminal_input::InputOrigin::Fork(parent_pane_id.to_owned());
        self.discard_input_request(&origin, "unconfirmed");
    }

    /// The person answered what the fork's agent asked: what they type next
    /// waits for its chat again, so none of it joins or loses to the commands
    /// the fork types there.
    pub(crate) fn hold_fork_input_again(&mut self, parent_pane_id: &str, pane_id: &str) {
        let origin = super::terminal_input::InputOrigin::Fork(parent_pane_id.to_owned());
        self.input_requests.open(
            &format!("fork-answered-{}", unix_milliseconds()),
            origin.clone(),
            std::time::Instant::now(),
        );
        self.hold_input_request_for(&origin, pane_id);
    }

    pub fn ingest_fork_result(
        &mut self,
        parent_pane_id: &str,
        result: Result<String, String>,
        elapsed_ms: u128,
    ) -> bool {
        let (changed, read) = self.change_look(|runtime| {
            runtime.ingest_fork_result_steps(parent_pane_id, result, elapsed_ms)
        });
        changed || read
    }

    /// The steps of `ingest_fork_result`, which runs them as one selection (`look.rs`).
    fn ingest_fork_result_steps(
        &mut self,
        parent_pane_id: &str,
        result: Result<String, String>,
        elapsed_ms: u128,
    ) -> bool {
        let pending = self.forks_in_flight.remove(parent_pane_id);
        // If `link_fork` could not reserve a fork wait (e.g. wait cap full),
        // the pane is now an ordinary observed agent and can register as a root.
        self.observe_unregistered_agents();
        let origin = super::terminal_input::InputOrigin::Fork(parent_pane_id.to_owned());
        // Either outcome leaves the process, because a fork that produced no
        // pane and no message is the report the operator brought: a modal
        // appeared and nothing else happened.
        match result {
            Ok(forked_pane_id) => {
                if let Some(pending) = &pending
                    && pending.profile.is_none()
                {
                    self.record_pane_launch(
                        &forked_pane_id,
                        &pending.kind,
                        &pending.name,
                        &pending.launch,
                        pending.profile.as_ref(),
                        None,
                    );
                }
                self.push_diagnostic(
                    "pane.fork.created",
                    format!("Forked pane {parent_pane_id} into {forked_pane_id} in {elapsed_ms}ms"),
                );
                crate::diagnostic!(serde_json::json!({
                    "component": "pane_fork",
                    "kind": "pane.fork.created",
                    "pane_id": parent_pane_id,
                    "forked_pane_id": forked_pane_id,
                    "duration_ms": elapsed_ms,
                }));
                // Keys typed since the press reach the fork's agent now that
                // it has started, never its launch command; a fork that did
                // not take the keyboard was not where they were going.
                self.resolve_input_request(&origin, &forked_pane_id);
                true
            }
            Err(message) => {
                self.discard_input_request(&origin, "failed");
                let (tab_id, pane_id, focused, generation, screen) = pending
                    .map(|pending| {
                        (
                            pending.tab_id,
                            pending.pane_id,
                            pending.focused,
                            Some(pending.generation),
                            pending.screen,
                        )
                    })
                    .unwrap_or_default();
                // The worker closed the pane it made, so what was drawn for
                // it goes now rather than at its bound.
                match (tab_id, pane_id) {
                    (Some(tab_id), _) => {
                        self.take_back_created_tab(&tab_id);
                        if let Some(store) = self.workspace_views.as_mut() {
                            store.agent_placements.remove(&tab_id);
                        }
                    }
                    (None, Some(pane_id)) => self.take_back_answered_split(&pane_id),
                    (None, None) => {}
                }
                // The worker closed the pane the keyboard went to; it goes
                // back to the source the operator forked, unless they have
                // moved on since.
                if let Some(pane) = focused
                    && generation == Some(self.live_generation)
                    && self.snapshot.focused.pane_id.as_deref() == Some(pane.as_str())
                {
                    self.on_screen(screen, |runtime| {
                        runtime.focus_pane(
                            parent_pane_id.to_owned(),
                            PaneFocusOrigin::Operator,
                            None,
                        );
                    });
                }
                self.set_error(
                    "pane.fork_failed",
                    format!("Pane {parent_pane_id} could not be forked: {message}"),
                    true,
                );
                crate::diagnostic!(serde_json::json!({
                    "component": "pane_fork",
                    "kind": "pane.fork_failed",
                    "pane_id": parent_pane_id,
                    "message": message,
                    "duration_ms": elapsed_ms,
                }));
                true
            }
        }
    }

    pub fn ingest_remote_control_result(
        &mut self,
        target_id: &str,
        request_id: &str,
        action: RemoteControlAction,
        result: Result<RemoteControlOutcome, String>,
        elapsed_ms: u128,
    ) -> bool {
        self.ingest_remote_control_result_with_generation(
            target_id, request_id, action, result, elapsed_ms, None,
        )
    }

    pub(crate) fn ingest_remote_control_result_with_generation(
        &mut self,
        target_id: &str,
        request_id: &str,
        action: RemoteControlAction,
        result: Result<RemoteControlOutcome, String>,
        elapsed_ms: u128,
        connection_generation: Option<u64>,
    ) -> bool {
        self.ingest_remote_control_result_with_failure(
            target_id,
            request_id,
            action,
            result.map_err(live::ControlFailure::Definite),
            elapsed_ms,
            connection_generation,
        )
    }

    pub(crate) fn ingest_remote_control_failure_with_generation(
        &mut self,
        target_id: &str,
        request_id: &str,
        action: RemoteControlAction,
        result: Result<RemoteControlOutcome, live::ControlFailure>,
        elapsed_ms: u128,
        connection_generation: Option<u64>,
    ) -> bool {
        self.ingest_remote_control_result_with_failure(
            target_id,
            request_id,
            action,
            result,
            elapsed_ms,
            connection_generation,
        )
    }

    // Account for a confirmed creation even when its connection has since left.
    // This records placement only; focus and the device catalog need a current answer.
    fn settle_remote_terminal_creation(
        &mut self,
        target_id: &str,
        action: &RemoteControlAction,
        result: &Result<RemoteControlOutcome, live::ControlFailure>,
    ) -> bool {
        let (cwd, admission_id, group, area) = match action {
            RemoteControlAction::CreateTab {
                cwd,
                admission_id,
                group_id,
                area_id,
                ..
            }
            | RemoteControlAction::OpenOwner {
                cwd,
                admission_id,
                group_id,
                area_id,
                ..
            } => (cwd, admission_id, group_id, area_id),
            _ => return false,
        };
        if result.as_ref().is_err_and(|error| error.is_ambiguous()) {
            return false;
        }
        let key = (target_id.to_owned(), cwd.clone());
        if let Some(id) = admission_id {
            // Forgetting a device also ends its pending creations.
            if self.workspace_views.as_ref().is_none_or(|store| {
                store
                    .agent_admissions
                    .get(&key)
                    .is_none_or(|claims| !claims.contains(&format!("create:{id}")))
            }) {
                return false;
            }
            self.finish_agent_creation(&key, *id);
        }
        if let Some(key) = remote_tab_creation_key(target_id, action) {
            self.remote_tab_creations_in_flight.remove(&key);
        }
        let placement_capacity = self.agent_placement_capacity(None);
        if let Ok(RemoteControlOutcome::Acknowledged {
            created_tab_id: Some(tab),
            ..
        }) = result
            && let Some(area) = area
            && let Some(store) = self.workspace_views.as_mut()
        {
            if placement_capacity {
                store.agent_placements.insert(
                    crate::address::scoped_tab_id(target_id, tab),
                    (key, group.as_deref().map(str::to_owned), area.clone(), None),
                );
            } else {
                self.push_diagnostic(
                    "agent_layout.placement_limit",
                    "Too many pending Agent tab placements",
                );
            }
        }
        true
    }

    fn ingest_remote_control_result_with_failure(
        &mut self,
        target_id: &str,
        request_id: &str,
        action: RemoteControlAction,
        result: Result<RemoteControlOutcome, live::ControlFailure>,
        elapsed_ms: u128,
        connection_generation: Option<u64>,
    ) -> bool {
        let report = self.registration_terminal_report(target_id, request_id);
        // A device's tab move is held per checkout like this machine's, and
        // its own record already names the connection that carried it.
        if let RemoteControlAction::RenameTab { request_id, .. } = &action {
            return self.ingest_tab_rename_result(
                request_id,
                result
                    .map(|_| ())
                    .map_err(|error| error.message().to_owned()),
            );
        }
        if let RemoteControlAction::MoveTab {
            checkout_id,
            tab_id,
            expected_order,
            generation,
            connection_generation,
            ..
        } = &action
        {
            return self.ingest_tab_move_result(
                TabMoveResultContext {
                    checkout_id,
                    tab_id,
                    expected_order,
                    generation: *generation,
                    connection_generation: *connection_generation,
                    elapsed_ms,
                },
                result,
            );
        }
        // Any answer, from an earlier connection or after its deadline too,
        // ends the creation it was sent for, so the same tab can be asked for again.
        if let Some(key) = remote_tab_creation_key(target_id, &action) {
            self.remote_tab_creations_in_flight.remove(&key);
        }
        let action_kind = action.kind();
        let remote_operation_key = (target_id.to_owned(), request_id.to_owned());
        if let Some(generation) = connection_generation {
            if self
                .remote_connection_generations
                .get(target_id)
                .copied()
                .unwrap_or(0)
                != generation
            {
                // Its navigation is stale; a definite terminal creation still owns
                // an admission and a group placement that must be settled.
                self.drop_pending_choice(target_id, request_id);
                self.settle_device_session_close(target_id, request_id, false);
                let settled = if matches!(
                    &action,
                    RemoteControlAction::CreateTab {
                        admission_id: Some(_),
                        ..
                    } | RemoteControlAction::OpenOwner {
                        admission_id: Some(_),
                        ..
                    }
                ) {
                    self.settle_remote_terminal_creation(target_id, &action, &result)
                } else {
                    false
                };
                self.push_diagnostic(
                    "remote.control.stale_result",
                    format!(
                        "Ignored remote {action_kind} result for {target_id} from connection generation {generation}"
                    ),
                );
                return settled;
            }
            if self
                .remote_operations
                .get(&remote_operation_key)
                .is_some_and(|operation| operation.connection_generation != generation)
            {
                self.drop_pending_choice(target_id, request_id);
                return false;
            }
        }
        let tracked_remote_operation = self.remote_operations.contains_key(&remote_operation_key);
        let is_pane_focus = matches!(
            &action,
            RemoteControlAction::Pane(PaneControlAction::Focus { .. })
        );
        if self
            .remote_operations
            .get(&remote_operation_key)
            .and_then(|operation| operation.deadline_at_unix_ms)
            .is_some_and(|deadline| deadline <= unix_milliseconds())
        {
            let message =
                "Remote result arrived after its deadline; no mutation was resent".to_owned();
            self.drop_pending_choice(target_id, request_id);
            self.settle_device_session_close(target_id, request_id, false);
            self.fail_remote_operation_reported(
                report,
                &remote_operation_key,
                message.clone(),
                true,
            );
            if is_pane_focus {
                self.finish_pane_focus_request_by_id(request_id, "failed", Some(message), true);
            }
            return true;
        }
        self.settle_remote_terminal_creation(target_id, &action, &result);
        self.settle_device_session_close(target_id, request_id, result.is_ok());
        if result.is_err() {
            self.drop_pending_choice(target_id, request_id);
        }
        match result {
            Ok(RemoteControlOutcome::Acknowledged {
                created_tab_id,
                created_pane_id,
            }) => {
                if tracked_remote_operation {
                    self.acknowledge_remote_operation(
                        target_id,
                        request_id,
                        created_pane_id.clone(),
                    );
                }
                if is_pane_focus {
                    self.finish_pane_focus_request_by_id(request_id, "succeeded", None, false);
                }
                if let (
                    Some(tab_id),
                    RemoteControlAction::CreateTab { cwd, .. }
                    | RemoteControlAction::OpenOwner { cwd, .. },
                ) = (created_tab_id.as_deref(), &action)
                {
                    self.note_terminal_choice(
                        target_id,
                        request_id,
                        crate::address::scoped_tab_id(target_id, tab_id),
                    );
                    self.record_created_device_tab(target_id, tab_id, cwd);
                }
                self.acknowledge_choice(target_id, request_id);
                let mut receipt = String::new();
                if let Some(tab_id) = created_tab_id.as_deref() {
                    receipt.push_str(&format!("; created tab {tab_id}"));
                }
                if let Some(pane_id) = created_pane_id.as_deref() {
                    receipt.push_str(&format!("; created pane {pane_id}"));
                }
                self.push_diagnostic(
                    "remote.control.ready",
                    format!(
                        "{action_kind} for {target_id} acknowledged in {elapsed_ms} ms{receipt}; awaiting authoritative event"
                    ),
                );
                crate::diagnostic!(serde_json::json!({
                    "component": "remote_control",
                    "kind": "remote.control.ready",
                    "target": target_id,
                    "request_id": request_id,
                    "action": action_kind,
                    "created_tab_id": created_tab_id,
                    "created_pane_id": created_pane_id,
                    "duration_ms": elapsed_ms,
                }));
            }
            // A tab move is settled above; no other action reports an order.
            Ok(RemoteControlOutcome::TabsOrdered { .. }) => {
                self.drop_pending_choice(target_id, request_id);
                if tracked_remote_operation {
                    self.fail_remote_operation_reported(
                        report,
                        &remote_operation_key,
                        format!("{action_kind} returned a tab-order outcome"),
                        false,
                    );
                }
                if is_pane_focus {
                    self.finish_pane_focus_request_by_id(
                        request_id,
                        "failed",
                        Some(format!(
                            "{action_kind} for {target_id} returned an invalid outcome"
                        )),
                        true,
                    );
                }
                if !tracked_remote_operation {
                    self.report_remote_failure(
                        report,
                        target_id,
                        "remote.control.failed",
                        format!("{action_kind} for {target_id} returned a tab order remotely"),
                        false,
                    );
                }
            }
            Err(error) => {
                let message = error.message().to_owned();
                if tracked_remote_operation {
                    let ambiguous = error.is_ambiguous();
                    self.fail_remote_operation_reported(
                        report,
                        &remote_operation_key,
                        if ambiguous {
                            format!(
                                "{message}; no mutation was resent and a fresh topology is required"
                            )
                        } else {
                            message.clone()
                        },
                        ambiguous,
                    );
                }
                if is_pane_focus {
                    self.finish_pane_focus_request_by_id(
                        request_id,
                        "failed",
                        Some(message.clone()),
                        true,
                    );
                }
                if !tracked_remote_operation {
                    self.report_remote_failure(
                        report,
                        target_id,
                        "remote.control.failed",
                        format!("{action_kind} for {target_id} failed: {message}"),
                        true,
                    );
                }
                crate::diagnostic!(serde_json::json!({
                    "component": "remote_control",
                    "kind": "remote.control.failed",
                    "target": target_id,
                    "request_id": request_id,
                    "action": action_kind,
                    "message": message,
                    "duration_ms": elapsed_ms,
                }));
            }
        }
        true
    }

    /// Names each agent by the project and checkout its pane sits in, as the
    /// sidebar tree shows them. The engine's own workspace label ("hide main") is
    /// a launcher artifact that can span two repositories, so it is kept only
    /// for a pane the navigator has not placed.
    pub(super) fn place_agents_in_navigator(&self, agents: &mut [SidebarAgentSnapshot]) {
        for agent in agents {
            let placed = self
                .snapshot
                .navigator
                .workspaces
                .iter()
                .find_map(|workspace| {
                    workspace.checkouts.iter().find_map(|checkout| {
                        checkout
                            .tabs
                            .iter()
                            .flat_map(|tab| tab.panes.iter())
                            .any(|pane| pane.id == agent.pane_id)
                            .then(|| (workspace.label.clone(), checkout.label.clone()))
                    })
                });
            if let Some((workspace_label, checkout_label)) = placed {
                agent.workspace_label = workspace_label;
                agent.checkout_label = Some(checkout_label);
            }
        }
    }

    /// Lays on each row the answers its session still waits for and who
    /// will give each. The ledger is the only source of that fact, so it is
    /// laid here, before the lineage decides from the recipients whether an
    /// answer is still being made (docs/status-model.md, A quiet row that
    /// waits). A recipient the projection cannot vouch for is left out: a
    /// code-owned one has no row, and one on a server that is not answering
    /// (`unreachable`) shows a state that may no longer hold.
    fn lay_awaited_replies(
        &self,
        agents: &mut [SidebarAgentSnapshot],
        unreachable: &HashSet<String>,
    ) {
        let ledger = self.delivery_ledger.as_ref().ok();
        let now = unix_milliseconds();
        for agent in agents {
            let awaited = ledger
                .map(|ledger| {
                    ledger
                        .awaited_answers(&agent.pane_id, agent.lineage_session.as_deref(), now)
                        // A turn the session began after the letter went out
                        // took the request up without the reply, so that
                        // wait is over.
                        .filter(|letter| {
                            !crate::agent_state::escalation::took_up_request_after(
                                agent,
                                letter.created_at_unix_ms,
                            ) && !letter.recipient.code_owned()
                                && !unreachable.contains(&letter.recipient.pane_id)
                        })
                        .map(|letter| crate::model::AwaitedReply {
                            recipient_pane_id: letter.recipient.pane_id.clone(),
                            recipient_session: letter.recipient.session.clone(),
                            taken_in: !letter.awaiting_intake(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            agent.awaited_replies = awaited;
        }
    }

    /// Marks the rows Hide itself started. The ledger is the only source of
    /// that fact, so it is laid here with the other ledger facts, and never
    /// from a branch or worktree name (PRD hide-ai-origin-mark D-07). A row
    /// matches while its registration is live and its session is the one the
    /// registration holds, so a later agent in a reused pane is not marked.
    /// A device's pane is registered under the id the core names it by
    /// (`remote:<device>:pane:<pane>`), so one comparison serves both. The
    /// pane of an automation's start that is still asked is the run's before
    /// its agent registers (`StartingPane`), so its row never stands as the
    /// operator's in between.
    fn lay_hide_ai(&self, agents: &mut [SidebarAgentSnapshot]) {
        for agent in agents {
            let starting = self.hide_started.starting.iter().find(|starting| {
                starting.pane_id == agent.pane_id && self.automation_asking(&starting.intent)
            });
            agent.hide_ai = self
                .hide_started
                .agents
                .iter()
                .find(|started| {
                    started.pane_id == agent.pane_id
                        && started.session.is_some()
                        && started.session == agent.lineage_session
                })
                .map(|started| (Some(started.agent_id.as_str()), started.task.as_ref()))
                .or_else(|| starting.map(|starting| (None, starting.task.as_ref())))
                .map(|(agent_id, task)| {
                    let home = task.and_then(|task| task.kind.home());
                    // Only a kind with a home has an attempt to read; a kind
                    // this build does not know stays an operator row (D-19).
                    let attempt = home.and_then(|_| match task?.kind {
                        crate::coordination::TaskKind::MemoryPromote => {
                            self.project_memory.promotions.home_attempt(agent_id?)
                        }
                        crate::coordination::TaskKind::SuggestionApply => {
                            self.suggestions_work.apply.home_attempt(agent_id?)
                        }
                        // The automation screen keeps no attempt of its own:
                        // its run is the row's.
                        crate::coordination::TaskKind::Automation
                        | crate::coordination::TaskKind::Unknown(_) => None,
                    });
                    crate::model::HideAiSnapshot {
                        task: task.cloned(),
                        home,
                        workspace_id: attempt.and_then(|attempt| {
                            self.catalog_workspaces()
                                .find(|workspace| {
                                    workspace.device_id == attempt.node.as_str()
                                        && workspace.path == attempt.root
                                })
                                .map(|workspace| workspace.id.clone())
                        }),
                        turn: attempt.and_then(|attempt| {
                            super::memory_promotion::home_turn(
                                attempt.pull,
                                crate::agent_state::is_running(agent),
                                attempt.ready,
                            )
                        }),
                        once: task.is_some_and(|task| {
                            task.kind == crate::coordination::TaskKind::Automation
                                && task
                                    .target
                                    .as_deref()
                                    .is_some_and(|id| self.automation_once(id))
                        }),
                    }
                });
        }
    }

    /// Marks the rows a connection started: the agents it started and those
    /// delegated under them (`started::ToolWork`), matched as Hide AI's are,
    /// by pane and the session the registration holds. The work is the
    /// operator's, and the mark names the connection as its starter (PRD
    /// external-connections D-12).
    fn lay_tool_work(&self, agents: &mut [SidebarAgentSnapshot]) {
        let work = &self.hide_started.tool_work;
        for agent in agents {
            agent.tool = work
                .iter()
                .find(|work| {
                    !work.ended
                        && work.pane_id == agent.pane_id
                        && work.session.is_some()
                        && work.session == agent.lineage_session
                })
                .map(|work| self.tool_work_snapshot(work));
        }
    }

    /// The checkouts Hide made for the agents Hide AI started, so the
    /// sidebar tree draws them by one rule (PRD hide-ai-work-home D-17); one
    /// a connection started is the operator's, as every connection's work
    /// is (PRD external-connections D-12). A spawn's machine is the id of
    /// the device the shell names its Projects by (this node's own id for a
    /// local one), so it is the checkout's device as it stands.
    fn hide_ai_checkouts(&self) -> Vec<crate::model::HideAiCheckoutSnapshot> {
        self.hide_started
            .checkouts
            .iter()
            .filter(|started| started.tool.is_none())
            .map(|started| crate::model::HideAiCheckoutSnapshot {
                device_id: started.machine.clone(),
                path: started.path.clone(),
                task: started.task.clone(),
                tool: started.tool.as_ref().map(|tool| tool.name.clone()),
            })
            .collect()
    }

    /// This machine's rows followed by every device's last session rows, each
    /// parent resolved across machines and the lineage applied over all of
    /// them.
    ///
    /// It is the one lineage the read axis compares: a row's fingerprint
    /// carries what its descendants send, and a child on a device is one of
    /// them. A pass that built the tree from this machine's rows alone and
    /// another that built it with the devices' read the same parent two
    /// ways, so the parent turned unread and read again on every focus move.
    pub(super) fn lineage_across_machines(
        &mut self,
        local: Vec<SidebarAgentSnapshot>,
    ) -> Vec<SidebarAgentSnapshot> {
        let machine_targets = self
            .device_machine_ids
            .iter()
            .map(|(target, machine)| (machine.clone(), target.clone()))
            .collect::<BTreeMap<_, _>>();
        let mut unresolved = HashSet::new();
        let mut agents = Vec::new();
        let mut workspaces = self.snapshot.navigator.workspaces.clone();

        let resolve = |agent: &mut SidebarAgentSnapshot,
                       origin: Option<&str>,
                       unresolved: &mut HashSet<String>| {
            let Some(parent) = agent.declared_parent_pane_id.as_deref() else {
                agent.spawned_from_pane_id = None;
                return;
            };
            agent.spawned_from_pane_id = match agent.spawned_from_machine_id.as_deref() {
                None => Some(match origin {
                    Some(target) => crate::address::scoped_pane_id(target, parent),
                    None => parent.to_owned(),
                }),
                Some(machine) if self.node == machine => Some(parent.to_owned()),
                Some(machine) => machine_targets
                    .get(machine)
                    .map(|target| crate::address::scoped_pane_id(target, parent)),
            };
            if agent.spawned_from_machine_id.is_some() && agent.spawned_from_pane_id.is_none() {
                unresolved.insert(agent.pane_id.clone());
            }
        };

        for mut agent in local {
            resolve(&mut agent, None, &mut unresolved);
            agents.push(agent);
        }
        let local_count = agents.len();
        for remote in &self.snapshot.status.remote {
            if let Some(session) = &remote.session {
                workspaces.extend(session.workspaces.clone());
                for mut agent in session.agents.clone() {
                    resolve(&mut agent, Some(&remote.target_id), &mut unresolved);
                    agents.push(agent);
                }
            }
        }
        for pane in unresolved.difference(&self.unresolved_machine_lineage) {
            crate::diagnostic!(serde_json::json!({
                "component": "lineage",
                "kind": "parent_machine_unresolved",
                "pane_id": pane,
                "message": "The parent machine is disconnected or has no matching machine identity",
            }));
        }
        self.unresolved_machine_lineage = unresolved;
        // A device that is not connected keeps its last session for the
        // lineage below, but its rows are neither shown nor closable, so no
        // close ever names them (PRD close-agent-subtree D-16), and nothing
        // there is known to be making an answer or to work on.
        let unreachable = self
            .snapshot
            .status
            .remote
            .iter()
            .filter(|remote| remote.state != "connected")
            .filter_map(|remote| remote.session.as_ref())
            .flat_map(|session| session.agents.iter().map(|agent| agent.pane_id.clone()))
            .collect::<HashSet<_>>();
        for agent in &mut agents {
            agent.out_of_reach = unreachable.contains(&agent.pane_id);
        }
        self.lay_awaited_replies(&mut agents, &unreachable);
        self.lay_checks(&mut agents);
        self.lay_hide_ai(&mut agents);
        self.lay_tool_work(&mut agents);
        self.lay_bot_work(&mut agents);
        self.lay_unseen_views(&mut agents);
        self.lay_human_turns(&mut agents);
        crate::agent_state::apply_lineage(
            &mut agents,
            &workspaces,
            &self.snapshot.ui_state.expanded_agent_pane_ids,
        );
        // The lineage has just said which of this machine's rows are
        // delegated; a question laid before it knew is lifted from them here,
        // so every caller reads one answer (`settle_delegated_asks`).
        let node = self.node.as_str().to_owned();
        if self.settle_delegated_asks(&node, &mut agents[..local_count]) {
            crate::agent_state::apply_lineage(
                &mut agents,
                &workspaces,
                &self.snapshot.ui_state.expanded_agent_pane_ids,
            );
        }
        if !unreachable.is_empty() {
            for agent in &mut agents {
                agent
                    .close_descendant_pane_ids
                    .retain(|pane| !unreachable.contains(pane));
            }
        }
        agents
    }

    pub(super) fn refresh_agent_lineage(&mut self) -> bool {
        let before_local = self.snapshot.navigator.agents.clone();
        let before_remote = self
            .snapshot
            .status
            .remote
            .iter()
            .map(|remote| {
                (
                    remote.target_id.clone(),
                    remote
                        .session
                        .as_ref()
                        .map(|session| session.agents.clone()),
                )
            })
            .collect::<Vec<_>>();
        let agents = self.lineage_across_machines(before_local.clone());
        let resolved = agents
            .into_iter()
            .map(|agent| (agent.pane_id.clone(), agent))
            .collect::<BTreeMap<_, _>>();
        for agent in &mut self.snapshot.navigator.agents {
            if let Some(row) = resolved.get(&agent.pane_id) {
                *agent = row.clone();
            }
        }
        for remote in &mut self.snapshot.status.remote {
            if let Some(session) = &mut remote.session {
                for agent in &mut session.agents {
                    if let Some(row) = resolved.get(&agent.pane_id) {
                        *agent = row.clone();
                    }
                }
            }
        }
        let changed = before_local != self.snapshot.navigator.agents
            || before_remote.iter().any(|(target, before)| {
                self.snapshot
                    .status
                    .remote
                    .iter()
                    .find(|remote| &remote.target_id == target)
                    .and_then(|remote| remote.session.as_ref())
                    .map(|session| &session.agents)
                    != before.as_ref()
            });
        let hide_ai_checkouts = self.hide_ai_checkouts();
        let changed = changed | (self.snapshot.navigator.hide_ai_checkouts != hide_ai_checkouts);
        self.snapshot.navigator.hide_ai_checkouts = hide_ai_checkouts;
        // Machine identity, remote arrival and local arrival all publish the
        // same ownership transition, including normal tab placement.
        let changed = changed | self.sync_pane_lineage();
        // The request block reads the lineage (a delegated child's first
        // request is its parent's), so it is built after it.
        changed | self.sync_request_rows()
    }

    /// Logs the descendants whose activity the engine cannot classify, once per
    /// change in that count per row: they are left off the badge because a
    /// count the projection cannot vouch for is not drawn (PRD B7).
    pub(super) fn log_unknown_descendants(
        previous: &[SidebarAgentSnapshot],
        current: &[SidebarAgentSnapshot],
    ) {
        for agent in current {
            let unknown = agent.descendant_counts.unknown;
            let before = previous
                .iter()
                .find(|row| row.pane_id == agent.pane_id)
                .map(|row| row.descendant_counts.unknown)
                .unwrap_or(0);
            if unknown > 0 && unknown != before {
                crate::diagnostic!(serde_json::json!({
                    "component": "session",
                    "kind": "lineage.unknown_descendants",
                    "pane_id": agent.pane_id,
                    "unknown": unknown,
                }));
            }
        }
    }
}

impl Runtime {
    /// A device folder the helper has not confirmed has no known kind, so
    /// which owner it gets (a bound worktree workspace or a marked one) is
    /// unknown; nothing is opened on a guess, and the device's catalog notice
    /// says why it is unconfirmed.
    fn refuse_unconfirmed_owner(
        &mut self,
        report: FailureReport,
        target_id: &str,
        checkout: &CheckoutSnapshot,
    ) {
        self.report_remote_failure(
            report,
            target_id,
            "remote.control.checkout_unconfirmed",
            format!(
                "{} on {target_id} is not confirmed yet; no tab was opened",
                checkout.path
            ),
            true,
        );
    }

    /// Tells a remote request's failure to whoever `report` names.
    fn report_remote_failure(
        &mut self,
        report: FailureReport,
        target_id: &str,
        kind: &str,
        message: impl Into<String>,
        retryable: bool,
    ) {
        match report {
            FailureReport::Notice => self.set_error(kind, message, retryable),
            FailureReport::Log { kind: logged } => {
                self.push_diagnostic(logged, format!("{target_id} ({kind}): {}", message.into()))
            }
        }
    }

    /// Ends a remote operation that failed (`ambiguous`: whose effect is
    /// unknown). One the operator asked for stays shown, to retry or to
    /// check; one the core made on its own is dropped and logged.
    fn fail_remote_operation_reported(
        &mut self,
        report: FailureReport,
        key: &(String, String),
        message: String,
        ambiguous: bool,
    ) {
        match report {
            FailureReport::Notice if ambiguous => {
                self.mark_remote_operation_unknown(key, message);
            }
            FailureReport::Notice => self.fail_remote_operation(&key.0, &key.1, message),
            FailureReport::Log { .. } => {
                if let Some(operation) = self.remote_operations.remove(key) {
                    self.sync_async_operations();
                    self.report_remote_failure(report, &key.0, &operation.kind, message, true);
                }
            }
        }
    }
}

/// Who is told when a remote request fails. A request the operator made
/// tells them (`last_error`, and a failed operation to retry); one the core
/// makes on its own, such as a device project's first terminal, tells the
/// diagnostic log under `kind` and leaves nothing on screen (design
/// principle 13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FailureReport {
    Notice,
    Log { kind: &'static str },
}

/// The checkout a device row names: the named checkout of that project, or
/// with no checkout named, the project's first.
pub(super) fn remote_checkout<'a>(
    session: &'a RemoteSessionSnapshot,
    workspace_id: &str,
    checkout_id: Option<&str>,
) -> Option<(&'a WorkspaceSnapshot, &'a CheckoutSnapshot)> {
    let project = session
        .workspaces
        .iter()
        .find(|workspace| workspace.id == workspace_id)?;
    let checkout = match checkout_id {
        Some(checkout_id) => project
            .checkouts
            .iter()
            .find(|checkout| checkout.id == checkout_id)?,
        None => project.checkouts.first()?,
    };
    Some((project, checkout))
}

/// A device pane's children and ancestors, from that device's own lineage,
/// so its header carries the same child row and Return as a pane on this
/// machine (S6 B14-B16, B21). A device pane has no local hook tokens; the
/// projection reports it as uninstrumented for in-process counts, while its
/// engine-declared children are still known.
fn sync_remote_pane_relations(session: &mut RemoteSessionSnapshot) -> bool {
    let agents = &session.agents;
    let mut changed = false;
    for pane in session
        .workspaces
        .iter_mut()
        .flat_map(|workspace| workspace.checkouts.iter_mut())
        .flat_map(|checkout| checkout.tabs.iter_mut())
        .flat_map(|tab| tab.panes.iter_mut())
    {
        let children = crate::sidebar::project_pane_children(
            agents,
            &pane.id,
            &crate::agent_hooks::NO_TOKENS,
            &|_| None,
        );
        let lineage_path = crate::sidebar::project_lineage_path(agents, &pane.id);
        // A device's pane offers no fork, but a fork there still names its
        // source, as its rows do.
        let forked_from = agents
            .iter()
            .find(|agent| agent.pane_id == pane.id)
            .and_then(|agent| agent.forked_from.clone());
        if pane.fork.forked_from != forked_from {
            pane.fork.forked_from = forked_from;
            changed = true;
        }
        if pane.children != children {
            pane.children = children;
            changed = true;
        }
        if pane.lineage_path != lineage_path {
            pane.lineage_path = lineage_path;
            changed = true;
        }
    }
    changed
}

/// The keyboard move the core made for a fork, so a fork still starting can
/// tell it from a view the operator chose.
#[derive(Clone, Copy, Debug)]
pub(super) struct ForkFocus {
    /// `last_view_intent_serial` right after the move.
    pub(super) intent_serial: u64,
    /// `last_view_intent_serial` just before it: the operator's last choice.
    pub(super) prior_intent_serial: u64,
    /// The press that fork answered (`PendingFork::press`).
    pub(super) press: u64,
}

/// Whether a device request chooses where the device's keyboard goes, by
/// what the operator asked for and not by what the engine is asked to do for
/// it: a pane, a tab, a Workspace (an unopened one opens its owner) or a new
/// terminal there, as a tab or a split. Accepted for the device in front,
/// such a request is the operator's look chosen on the screen it was sent
/// from (`Runtime::choose_look_screen`); a zoom or a close chooses nothing.
/// Every kind is named, so a new one is classified where it is added.
pub(super) fn chooses_on_device(request: &RemoteControlRequest) -> bool {
    match request {
        RemoteControlRequest::FocusPane { .. }
        | RemoteControlRequest::FocusTab { .. }
        | RemoteControlRequest::FocusWorkspace { .. }
        | RemoteControlRequest::CreateTab { .. }
        | RemoteControlRequest::SplitPane { .. } => true,
        RemoteControlRequest::TogglePaneZoom { .. }
        | RemoteControlRequest::ClosePane { .. }
        | RemoteControlRequest::CloseTab { .. } => false,
    }
}

/// A fork the operator asked for, until its worker answers.
#[derive(Debug)]
pub(super) struct PendingFork {
    /// The order of the press among forks, so a later press keeps the
    /// keyboard from an earlier one that is still starting.
    pub(super) press: u64,
    /// The engine connection the press was made on.
    pub(super) generation: u64,
    /// The control lane's last serial at the press. A view chosen after it is
    /// the operator's, and the fork does not take the keyboard from it.
    pub(super) issued_serial: u64,
    /// Who asked for it: only the operator's press takes the keyboard.
    pub(super) origin: super::events::ForkOrigin,
    /// The screen the press was sent from (`LookInputs::pressed_on`): the
    /// fork's landing takes the keyboard on that screen, so a fork pressed in
    /// another machine's view counts only while that view shows
    /// (`docs/status-model.md`, Hide owns the read axis).
    pub(super) screen: Option<super::look::LookScreen>,
    /// The fork's tab once the engine named it, so a fork that fails leaves no
    /// placement or drawing waiting for a tab that was closed.
    pub(super) tab_id: Option<String>,
    /// The fork's pane once the engine named it, so a failed split is taken back.
    pub(super) pane_id: Option<String>,
    /// The name the fork's tab is made with, which its drawing carries.
    pub(super) tab_label: Option<String>,
    /// The fork's pane, once the engine made it and it took the keyboard.
    pub(super) focused: Option<String>,
    /// The source's agent kind and launch choice, and the name the fork
    /// starts under, which the fork's pane keeps once the fork started.
    pub(super) kind: String,
    pub(super) name: String,
    pub(super) launch: hide_agent_adapter::LaunchChoice,
    pub(super) profile: Option<crate::launch::LaunchProfile>,
}

/// What one machine's rows say for a first run.
enum FirstRun {
    /// The first agent of the fixed order switched on there and signed in.
    Ready(hide_ai::ProviderId),
    /// Its kit or an agent switched on there has not answered yet.
    Waiting,
    /// Every agent switched on there answered, and none is signed in.
    NoneReady,
}

/// The first-run answer of the rows of `device` (`None`: the core's own
/// machine) for the agents switched on and installed in its kit, `on`, which
/// is `None` while the kit has not answered.
fn first_run_ready(
    providers: &[crate::model::BackgroundAiProviderSnapshot],
    device: Option<&str>,
    on: Option<&std::collections::BTreeSet<hide_ai::ProviderId>>,
) -> FirstRun {
    let Some(on) = on else {
        return FirstRun::Waiting;
    };
    let rows: Vec<_> = providers
        .iter()
        .filter(|row| row.device_id.as_deref() == device)
        .filter_map(|row| Some((hide_ai::ProviderId::from_id(&row.id)?, row)))
        .filter(|(provider, _)| on.contains(provider))
        .collect();
    let ready: Vec<(hide_ai::ProviderId, hide_ai::Availability)> = rows
        .iter()
        .filter(|(_, row)| row.state == "ready")
        .map(|(provider, _)| (*provider, hide_ai::Availability::Ready))
        .collect();
    if let Some(provider) = hide_ai::AiSettings::provider_for_first_run(&ready) {
        return FirstRun::Ready(provider);
    }
    if rows.len() < on.len() || rows.iter().any(|(_, row)| row.state == "unread") {
        FirstRun::Waiting
    } else {
        FirstRun::NoneReady
    }
}

/// Each agent runtime's hook status on this machine, for one pass
/// (`Runtime::local_hook_statuses`).
pub(super) struct LocalHookStatuses {
    diagnosis: Option<hide_agent_hooks::Diagnosis>,
    from_kit: Vec<(
        hide_agent_adapter::HookDialect,
        Option<hide_agent_hooks::HookStatus>,
    )>,
}

impl LocalHookStatuses {
    pub(super) fn status_of(
        &self,
        dialect: hide_agent_adapter::HookDialect,
    ) -> Option<hide_agent_hooks::HookStatus> {
        match hide_agent_hooks::AgentRuntime::from_dialect(dialect) {
            Some(runtime) => self
                .diagnosis
                .as_ref()
                .and_then(|diagnosis| diagnosis.status_of(runtime))
                .cloned(),
            None => self
                .from_kit
                .iter()
                .find(|(known, _)| *known == dialect)
                .and_then(|(_, status)| status.clone()),
        }
    }
}

/// A provider's row as `read` answered it, with the model lists `old` had
/// when the read asked none (`ai::NOT_OBSERVED`): a read nobody observes
/// still answers whether the agent is signed in, and the names a model shows
/// stay the ones last read, so a phone's mission card or a core text names a
/// model the same whether or not a screen reads lists now.
fn kept_lists(
    mut read: crate::model::BackgroundAiProviderSnapshot,
    old: &crate::model::BackgroundAiProviderSnapshot,
) -> crate::model::BackgroundAiProviderSnapshot {
    if read.lists_unread() {
        read.models = old.models.clone();
        read.model_labels = old.model_labels.clone();
        read.model_runs = old.model_runs.clone();
        read.cli_default_model = old.cli_default_model.clone();
        read.model_efforts = old.model_efforts.clone();
        read.models_fixed = old.models_fixed;
        read.models_unavailable_reason = old.models_unavailable_reason.clone();
        if read.profile_models.is_empty() {
            read.profile_models = old.profile_models.clone();
        }
    }
    read
}

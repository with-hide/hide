//! Temporary projects: a folder an agent opens with `hide <path>` is added
//! as a project that leaves the list once nothing works in it
//! (`crate::model::TemporaryProject`), so a measurement or a scratch folder
//! an agent needed does not stay among the operator's projects.
//!
//! It is in use while a live registration (running or asleep) works in one
//! of its checkouts, read from the delivery ledger, which a catalog read
//! before the engine has answered cannot empty, or while a pane is open in
//! it. Until an agent first works there, the agent that added it keeps it.
//! Once it is not in use and its opener has given way or ended, its
//! registration is retired as Remove project retires one with no panes; the
//! folder and the conversations stay on disk. The operator taking it (a
//! pin, an add, their own `hide <path>`, a tab or an agent started there)
//! makes it an ordinary project.

use super::project_open::holds;
use super::*;

impl Runtime {
    /// Whether `workspace_id` is a temporary project.
    pub(super) fn is_temporary_project(&self, workspace_id: &str) -> bool {
        self.snapshot
            .ui_state
            .workspace_registrations
            .iter()
            .any(|registration| registration.id == workspace_id && registration.temporary.is_some())
    }

    /// Takes the temporary project `workspace_id` as the operator's; true
    /// when it was one.
    pub(super) fn take_temporary_project(&mut self, workspace_id: &str) -> bool {
        let Some(registration) = self
            .snapshot
            .ui_state
            .workspace_registrations
            .iter_mut()
            .find(|registration| {
                registration.id == workspace_id && registration.temporary.is_some()
            })
        else {
            return false;
        };
        registration.temporary = None;
        crate::diagnostic!(serde_json::json!({
            "component": "registration", "kind": "temporary_project.taken",
            "workspace_id": workspace_id,
        }));
        self.persist_ui_state();
        true
    }

    /// Takes the temporary project a checkout of which holds `path` on
    /// `device` as the operator's; true when there was one.
    pub(super) fn take_temporary_project_holding(&mut self, device: &str, path: &str) -> bool {
        let workspace_id = self
            .catalog_workspaces()
            .filter(|workspace| workspace.device_id == device)
            .find(|workspace| {
                workspace
                    .checkouts
                    .iter()
                    .any(|checkout| holds(&checkout.path, path))
            })
            .map(|workspace| workspace.id.clone());
        workspace_id.is_some_and(|workspace_id| self.take_temporary_project(&workspace_id))
    }

    /// Lets go of each temporary project's opener once an agent works there,
    /// and retires each one nothing works in any more; true when any moved.
    /// Run whenever the ledger or the catalog changes. A project whose row
    /// the catalog does not list yet (a device's before its helper answers)
    /// is judged once it does.
    pub(super) fn settle_temporary_projects(&mut self) -> bool {
        if !self
            .snapshot
            .ui_state
            .workspace_registrations
            .iter()
            .any(|registration| registration.temporary.is_some())
        {
            return false;
        }
        let Ok(ledger) = self.delivery_state() else {
            return false;
        };
        let live = |id: &str| {
            ledger
                .agents
                .iter()
                .any(|record| record.id == id && !record.ended)
        };
        let mut started = Vec::new();
        let mut done = Vec::new();
        for registration in &self.snapshot.ui_state.workspace_registrations {
            let Some(temporary) = &registration.temporary else {
                continue;
            };
            // A guest may have joined a project opened by any agent here.
            // Only this machine's rows need the daemon's complete first
            // list. A device has its own session and no guest panes here.
            if !self.guests_resumed && registration.device_id == self.node.as_str() {
                continue;
            }
            let Some(workspace) = self
                .catalog_workspaces()
                .find(|workspace| workspace.id == registration.id)
            else {
                continue;
            };
            let roots: Vec<&str> = std::iter::once(registration.path.as_str())
                .chain(
                    workspace
                        .checkouts
                        .iter()
                        .map(|checkout| checkout.path.as_str()),
                )
                .collect();
            let registered = ledger.agents.iter().any(|record| {
                !record.ended
                    && record.machine == registration.device_id
                    && record
                        .project
                        .as_deref()
                        .is_some_and(|project| roots.iter().any(|root| holds(root, project)))
            });
            let open = workspace
                .checkouts
                .iter()
                .flat_map(|checkout| &checkout.tabs)
                .any(|tab| !tab.panes.is_empty());
            // A supervised child on a paired machine runs in its guest's
            // node. Its pane is reported by the tap, not our own engine.
            let guest = registration.device_id == self.node.as_str()
                && self
                    .snapshot
                    .navigator
                    .guest_panes
                    .iter()
                    .flat_map(|guest| &guest.panes)
                    .filter_map(|pane| pane.folder.as_deref())
                    .any(|path| roots.iter().any(|root| holds(root, path)));
            match (&temporary.opener, registered || open || guest) {
                (Some(_), true) => started.push(registration.id.clone()),
                (_, true) => {}
                (Some(opener), false) if live(opener) => {}
                (_, false) => done.push(registration.id.clone()),
            }
        }
        if started.is_empty() && done.is_empty() {
            return false;
        }
        for registration in &mut self.snapshot.ui_state.workspace_registrations {
            if started.contains(&registration.id)
                && let Some(temporary) = registration.temporary.as_mut()
            {
                temporary.opener = None;
            }
        }
        if !started.is_empty() {
            self.persist_ui_state();
        }
        for workspace_id in done {
            crate::diagnostic!(serde_json::json!({
                "component": "registration", "kind": "temporary_project.left",
                "workspace_id": workspace_id,
            }));
            self.retire_workspace_registration(&workspace_id);
        }
        true
    }
}

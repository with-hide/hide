//! Where the tab of a spawn that names a group goes (`hide agent spawn
//! --group`, with-hide/hide#4265): the operator's group of that name in the
//! checkout that lists the tab, made when missing.
//!
//! The group is the spawn's own (`SpawnRecord::group`), kept in the ledger,
//! and the step that places a pane Hide did not open where it goes
//! (`Runtime::relocate_delegated_child_panes`) places the tab from there once
//! the catalog lists it. The checkout is the catalog's, never the path the
//! caller typed, and a restart, a worktree listed late or a checkout with no
//! room only makes the step wait. Once the tab is placed, or the operator put
//! it somewhere first, the record says so (`Mutation::Grouped`) and the tab
//! is theirs to move.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::json;

use super::workspace_view::WorkspaceKey;
use super::{RELOCATION_RETRY_INTERVAL_MS, Runtime};
use crate::agent_groups::GroupError;
use crate::coordination::{Mutation, SpawnRecord};
use crate::model::{DeviceCatalogState, PaneSnapshot};

/// The role of Hide's own identity that records a placed tab.
pub(crate) const PLACE_ROLE: &str = "place";

/// The refusal, and the word a spawn's answer gives, for a checkout that
/// holds as many groups as it can.
pub(crate) const GROUP_LIMIT_CODE: &str = "group_limit";

/// What this run knows of the spawns that owe their tab a group, by spawn.
#[derive(Default)]
pub(super) struct SpawnGroups {
    /// The pane whose tab was placed, until the ledger says so too: a move
    /// since is the operator's.
    placed: BTreeMap<String, String>,
    /// When the checkout last had no room for the group.
    refused: BTreeMap<String, u64>,
}

impl SpawnGroups {
    /// Whether a refused one's interval ended after `since`, by `now`.
    pub(super) fn due(&self, since: u64, now: u64) -> bool {
        self.refused.values().any(|asked| {
            let at = asked.saturating_add(RELOCATION_RETRY_INTERVAL_MS);
            since < at && at <= now
        })
    }
}

/// What became of one placing.
enum Placing {
    /// Its tab is not listed in a place it can move from yet.
    Waits,
    /// Its checkout did not take it: it has no room for one more group.
    Refused(GroupError),
    /// It is in its group now.
    Placed,
    /// The operator put it in a group, or its pane in another tab, first.
    Theirs,
}

impl Runtime {
    /// Places the tab of every spawn that still owes one to the group it
    /// named, and answers whether one moved. It runs on each pass that can
    /// bring a tab or a spawn's record: a session of this machine or of a
    /// device, and a saved ledger. One its checkout has no room for is tried
    /// again on the next of them, and once an interval on a quiet machine
    /// (`tick_relocation_retries`).
    pub(super) fn place_grouped_spawns(&mut self, now: u64) -> bool {
        let Ok(ledger) = self.delivery_ledger.as_ref().map(Arc::clone) else {
            return false;
        };
        let owed: Vec<&SpawnRecord> = ledger
            .spawns
            .iter()
            .filter(|spawn| spawn.owes_group())
            .collect();
        let owes = |id: &str| owed.iter().find(|spawn| spawn.id == id);
        self.spawn_groups
            .placed
            .retain(|id, pane| owes(id).is_some_and(|spawn| spawn.pane.as_ref() == Some(pane)));
        self.spawn_groups.refused.retain(|id, _| owes(id).is_some());
        let mut moved = false;
        for spawn in owed {
            if self.spawn_groups.placed.contains_key(&spawn.id) {
                continue;
            }
            let (Some(pane), Some(name)) = (&spawn.pane, &spawn.group) else {
                continue;
            };
            match self.place_grouped_spawn(spawn, name, now) {
                Placing::Waits => continue,
                Placing::Refused(error) => {
                    if self
                        .spawn_groups
                        .refused
                        .insert(spawn.id.clone(), now)
                        .is_none()
                    {
                        crate::diagnostic!(json!({
                            "component": "spawn", "kind": "spawn.group_refused",
                            "spawn": spawn.id, "pane_id": pane, "error": format!("{error:?}"),
                        }));
                    }
                    continue;
                }
                Placing::Placed => moved = true,
                Placing::Theirs => {}
            }
            self.spawn_groups
                .placed
                .insert(spawn.id.clone(), pane.clone());
            self.spawn_groups.refused.remove(&spawn.id);
            self.post_grouped(&spawn.id, pane);
        }
        moved
    }

    fn place_grouped_spawn(&mut self, spawn: &SpawnRecord, name: &str, now: u64) -> Placing {
        let Some((key, tab)) = self
            .spawn_tab(spawn)
            .filter(|(key, _)| self.checkout_settled(key))
        else {
            return Placing::Waits;
        };
        if self
            .spawn_pane_id(spawn)
            .is_some_and(|pane| self.manually_placed_pane(&pane))
        {
            return Placing::Theirs;
        }
        let Some(view) = self
            .workspace_views
            .as_ref()
            .and_then(|store| store.views.get(&key.0, &key.1))
        else {
            return Placing::Waits;
        };
        if view.agent_tab_group(&tab).flatten().is_some() {
            return Placing::Theirs;
        }
        // It waits for a place among the checkout's 64 tabs, or for a pane
        // move under way in it.
        if view.agent_layout.tree.display(&tab).is_none() || self.pane_move_holds_tab(&tab) {
            return Placing::Waits;
        }
        // The tab on screen stays there with the keyboard, so its group comes
        // to the front with it; any other joins its group unseen.
        let on_screen = view.selected_agent_layout().active() == Some(tab.as_str())
            && self.front_workspace_key().as_ref() == Some(&key);
        let filed = self.file_tab(&key, &tab, on_screen, |view| {
            let group = view.ensure_own_group(name)?;
            if on_screen {
                view.move_agent_to_group(&tab, Some(&group), now)
            } else {
                view.file_ungrouped_tab(&tab, &group)
            }
        });
        match filed {
            Ok(()) => Placing::Placed,
            Err(error) => Placing::Refused(error),
        }
    }

    /// Queued for the ledger, never waited for: this runs under the runtime
    /// lock. A record that was not saved is written by the next run, which
    /// finds the tab in its group.
    fn post_grouped(&self, id: &str, pane: &str) {
        let posted = self
            .hide_delivery(PLACE_ROLE)
            .and_then(|(client, authority, actor)| {
                client.post(crate::delivery::worker::Effect::Agents {
                    authority,
                    actor,
                    mutation: Box::new(Mutation::Grouped {
                        id: id.to_owned(),
                        pane: pane.to_owned(),
                    }),
                })
            });
        crate::diagnostic!(json!({
            "component": "spawn", "kind": "spawn.grouped", "spawn": id, "pane_id": pane,
            "queued": posted.is_ok(), "code": posted.err(),
        }));
    }

    /// The checkout and the tab the catalog lists `spawn`'s pane in, on its
    /// own machine; none while it lists none or the pane's id names another
    /// terminal by now.
    fn spawn_tab(&self, spawn: &SpawnRecord) -> Option<(WorkspaceKey, String)> {
        let pane_id = self.spawn_pane_id(spawn)?;
        let own = |pane: &PaneSnapshot| {
            pane.id == pane_id
                && (spawn.terminal.is_none()
                    || pane.terminal_id.is_none()
                    || spawn.terminal == pane.terminal_id)
        };
        self.catalog_workspaces().find_map(|workspace| {
            workspace.checkouts.iter().find_map(|checkout| {
                let tab = checkout.tabs.iter().find(|tab| tab.panes.iter().any(own))?;
                Some((
                    (workspace.device_id.clone(), checkout.path.clone()),
                    tab.id.clone()?,
                ))
            })
        })
    }

    /// Whether the machine of `key` answered which project its folders belong
    /// to. Until then a tab stands under its own folder, and a group made
    /// there would be left behind when the tab moves to its checkout.
    fn checkout_settled(&self, key: &WorkspaceKey) -> bool {
        if key.0 == self.node.as_str() {
            return !self.catalog_from_coordinator || self.catalog_paths.knows(&key.1);
        }
        self.snapshot.status.remote.iter().any(|status| {
            status.target_id == key.0 && status.catalog.state == DeviceCatalogState::Ready
        })
    }

    /// Why the tab of spawn `id` is not in the group it named, for the
    /// spawn's answer: its checkout has no room for the group.
    pub(crate) fn spawn_group_unplaced(&self, id: &str) -> Option<&'static str> {
        let ledger = self.delivery_ledger.as_ref().ok()?;
        let spawn = ledger
            .spawns
            .iter()
            .find(|spawn| spawn.id == id && spawn.owes_group())?;
        let key = match self.spawn_tab(spawn) {
            Some((key, _)) => key,
            // Not listed yet: a worktree made where one stood before keeps
            // that one's groups.
            None => (
                crate::coordination::spawn_machine(ledger, spawn)?.to_owned(),
                spawn.path.clone()?,
            ),
        };
        self.group_full(&key, spawn.group.as_deref()?)
            .then_some(GROUP_LIMIT_CODE)
    }

    /// Refuses a spawn before anything is made when the checkout it would
    /// work in is listed and has no room for the group `name`: the project's
    /// checkout with `branch` out, or, with no branch, the deepest one holding
    /// the plain folder `repo`. A place the catalog cannot name yet is judged
    /// once the tab is there (`spawn_group_unplaced`).
    pub(crate) fn admit_spawn_group(
        &self,
        device: &str,
        repo: &str,
        branch: Option<&str>,
        name: &str,
    ) -> Result<(), String> {
        let path = match branch {
            Some(branch) => self
                .catalog_workspaces()
                .filter(|workspace| workspace.device_id == device)
                .filter(|workspace| {
                    workspace.path == repo || workspace.checkouts.iter().any(|row| row.path == repo)
                })
                .flat_map(|workspace| &workspace.checkouts)
                .find(|row| row.branch.as_deref() == Some(branch))
                .map(|row| row.path.clone()),
            None => self.checkout_holding(device, repo),
        };
        if path.is_some_and(|path| self.group_full(&(device.to_owned(), path), name)) {
            return Err(GROUP_LIMIT_CODE.into());
        }
        Ok(())
    }

    fn group_full(&self, key: &WorkspaceKey, name: &str) -> bool {
        self.workspace_views
            .as_ref()
            .and_then(|store| store.views.get(&key.0, &key.1))
            .is_some_and(|view| view.own_group_full(name))
    }
}

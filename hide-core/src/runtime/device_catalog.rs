//! A device's projects from its helper's facts (`crate::device_catalog`).
//!
//! The runtime keeps each device's session as the engine reported it and derives
//! the published one from it and the facts the device's helper has answered.
//! The facts are asked on a worker with the runtime lock released, once per
//! directory; a new directory in the session, or a new helper connection,
//! asks again. They are kept while the device is, up to a cap.

use super::agents::FailureReport;
use super::*;
use crate::device_catalog::{self, DeviceFacts, Fact};
use crate::node_access::{LinkError, call_as};
use crate::recover::lock;
use hide_project::ProjectFacts;
use std::time::Duration;

const FACTS_TIMEOUT: Duration = Duration::from_secs(15);
/// The directories, and the repositories, a device's answers are kept for.
/// They live as long as the device, so a pane back in a folder it left is
/// grouped at once; past this only what its session still shows is kept.
pub(super) const MAX_KNOWN_PATHS: usize = 1024;

type FactAnswers = Vec<(String, Fact)>;

impl Runtime {
    /// The published session for a device, grouped by the facts known now;
    /// its strips are placed by `place_device_strips`.
    pub(super) fn derive_device_session(
        &self,
        target: &str,
        raw: &RemoteSessionSnapshot,
    ) -> RemoteSessionSnapshot {
        let empty = DeviceFacts::default();
        let facts = self.device_facts.get(target).unwrap_or(&empty);
        let folders = self
            .snapshot
            .ui_state
            .workspace_registrations
            .iter()
            .filter(|registration| registration.device_id == target)
            .map(|registration| PathBuf::from(&registration.path))
            .collect::<Vec<_>>();
        let mut session = device_catalog::group(
            target,
            raw,
            facts,
            self.device_worktrees.get(target),
            &folders,
        );
        device_catalog::apply_registrations(
            target,
            &mut session,
            &self.snapshot.ui_state.workspace_registrations,
            facts,
        );
        crate::project_settings::apply_names(
            &self.snapshot.ui_state.project_settings,
            &mut session.workspaces,
        );
        crate::project_settings::apply_start_bases(
            &self.snapshot.ui_state.project_settings,
            &self.snapshot.ui_state.project_base_branches,
            &mut session.workspaces,
        );
        let reports_own_facts = self
            .link_origin(target)
            .is_some_and(LinkOrigin::reports_own_facts);
        if let Some(worktrees) = self.device_worktrees.get(target) {
            let measured = self.device_disk.get(target);
            for project in &mut session.workspaces {
                let Some(listed) = worktrees.projects.get(&project.path) else {
                    // A folder project is measured as one folder (D-27).
                    if !project.is_git && reports_own_facts {
                        let (measuring, queued) =
                            self.disk_sweep_marks(Some(target), &project.path);
                        project.disk = super::disk_sweep::folder_disk(
                            measured.map_or(&[][..], Vec::as_slice),
                            &project.path,
                            measuring,
                            queued,
                        );
                    }
                    continue;
                };
                let mut listed = listed.clone();
                // The one merged judgment, from the device's own pull
                // requests when this core reads them (PRD git-freshness D-06).
                let merged_heads = super::projects::with_review_proofs(
                    crate::worktrees::merged_heads(
                        self.device_github
                            .get(target)
                            .and_then(|github| github.project(&project.path)),
                        listed.base_branch.as_deref(),
                    ),
                    &self.review_merge_proofs,
                    Some(target),
                    &project.path,
                    listed.base_branch.as_deref(),
                );
                for worktree in &mut listed.worktrees {
                    worktree.merged = crate::worktrees::merged(
                        worktree.in_base,
                        worktree.head_sha.as_deref(),
                        merged_heads.as_ref(),
                    );
                }
                match measured {
                    Some(disk) => {
                        super::projects::measure_worktrees(&mut listed, disk);
                        device_catalog::apply_worktrees(project, &listed, target);
                        let marks = self.disk_sweep_marks(Some(target), &project.path);
                        project.disk = super::projects::project_disk(Some(&listed), marks);
                    }
                    None => device_catalog::apply_worktrees(project, &listed, target),
                }
                if let Some(found) = self
                    .device_github
                    .get(target)
                    .and_then(|github| github.project(&project.path))
                {
                    super::projects::associate_pull_requests(project, Some(found));
                    // A node's checkouts take the read's status with its
                    // issues (`project_node_issues`); a dialed device's here.
                    if !reports_own_facts {
                        for checkout in &mut project.checkouts {
                            checkout.github = found.status.clone();
                        }
                    }
                    // A node's project lists its pull requests on its PRs tab
                    // as this machine's does (D-29).
                    if reports_own_facts && project.is_git {
                        project.pull_requests = super::pull_requests::shown_pull_requests(
                            &found.pull_requests,
                            &project.checkouts,
                            unix_milliseconds(),
                        );
                        super::links::associate_pr_sessions(
                            &mut project.pull_requests,
                            self.snapshot
                                .link_summaries
                                .as_ref()
                                .and_then(|summaries| summaries.projects.get(&project.id)),
                        );
                    }
                }
            }
        }
        if reports_own_facts {
            self.project_node_issues(target, &mut session);
            for project in &mut session.workspaces {
                project.cleanup = self
                    .cleanup
                    .as_ref()
                    .filter(|review| review.workspace_id == project.id)
                    .cloned();
            }
        }
        if let Some(listeners) = self.device_ports.get(target) {
            device_catalog::apply_ports(&mut session, listeners);
        }
        self.judge_device_pane_children(target, &mut session);
        self.agent_scope_cache
            .restore_projects(&mut session.workspaces);
        let agents = session
            .agents
            .iter()
            .map(|agent| (agent.pane_id.as_str(), agent))
            .collect();
        let now = unix_milliseconds();
        let focused = crate::project_context::device_fold_focus(
            self.snapshot.navigator.focused_checkout_id.as_deref(),
            &session,
        );
        for workspace in &mut session.workspaces {
            crate::project_context::refresh_device_folds(
                workspace,
                &agents,
                &self.snapshot.navigator.sleeping_sessions,
                &self.snapshot.ui_state,
                focused.as_deref(),
                now,
            );
        }
        self.project_catalog_agent_groups(&mut session.workspaces);
        session
    }

    /// What each device agent pane's header says about the work it
    /// delegated, judged by the same function as a local pane's, from the
    /// pane's hook tokens and the device's own kit (PRD device-parity D-21,
    /// B14). A device whose kit Hide has not read yet leaves the cause
    /// unknown rather than guessing it.
    pub(super) fn judge_device_pane_children(
        &self,
        target: &str,
        session: &mut RemoteSessionSnapshot,
    ) {
        let declined = self
            .device_kit_declined(target)
            .is_some_and(|declined| declined.installed_nothing());
        let kit = self.kit_state(target);
        let status_of = |dialect: hide_agent_adapter::HookDialect| {
            crate::agent_hooks::device_hook_status(declined, &kit, dialect)
        };
        let update_of = |kind: &str| crate::agent_hooks::kit_update(&kit, kind);
        let none = std::collections::BTreeSet::new();
        let unreadable = |pane: &str| {
            let key = if crate::address::is_device_scoped(pane) {
                pane.to_owned()
            } else {
                crate::address::scoped_pane_id(target, pane)
            };
            self.delivery_observations
                .get(&key)
                .is_some_and(|observation| observation.unreadable.is_some())
        };
        let background = |pane: &str, session: Option<&str>| {
            let key = if crate::address::is_device_scoped(pane) {
                pane.to_owned()
            } else {
                crate::address::scoped_pane_id(target, pane)
            };
            self.agents_in_background.holds(target, &key, session)
        };
        let updates = crate::sidebar::PaneUpdates {
            update_of: &update_of,
            badged: self.update_badges.get(target).unwrap_or(&none),
            unreadable: &unreadable,
            background: &background,
        };
        let agents = &session.agents;
        let tokens = &session.pane_hook_tokens;
        for pane in session
            .workspaces
            .iter_mut()
            .flat_map(|project| project.checkouts.iter_mut())
            .flat_map(|checkout| checkout.tabs.iter_mut())
            .flat_map(|tab| tab.panes.iter_mut())
        {
            pane.children = crate::sidebar::project_pane_children_connected(
                agents,
                &pane.id,
                tokens
                    .get(&pane.id)
                    .unwrap_or(&crate::agent_hooks::NO_TOKENS),
                &status_of,
                kit.shares_codex_server(),
                &updates,
            );
        }
        // The subagents each of its sessions runs, from the same tokens and
        // kit, before the lineage that waits on them.
        for agent in &mut session.agents {
            (agent.subagents, agent.subagent_rows) = crate::sidebar::running_subagents(
                &agent.agent_kind,
                tokens
                    .get(&agent.pane_id)
                    .unwrap_or(&crate::agent_hooks::NO_TOKENS),
                &status_of,
            );
        }
    }

    /// Recomputes a device's published session and catalog state from what
    /// is known now. Returns whether either changed.
    pub(super) fn refresh_device_catalog(&mut self, target: &str) -> bool {
        let Some(raw) = self.device_raw_sessions.get(target) else {
            return false;
        };
        let mut session = self.derive_device_session(target, raw);
        let previous = self.update_badges.remove(target).unwrap_or_default();
        let (badged, newly) = crate::sidebar::update_badged_sessions(
            &session.agents,
            session
                .workspaces
                .iter()
                .flat_map(|project| project.checkouts.iter())
                .flat_map(|checkout| checkout.tabs.iter())
                .flat_map(|tab| tab.panes.iter())
                .map(|pane| (pane.id.as_str(), pane.children.as_ref())),
            &previous,
        );
        if !badged.is_empty() {
            self.update_badges.insert(target.to_owned(), badged);
        }
        let empty = DeviceFacts::default();
        let catalog =
            device_catalog::catalog_state(raw, self.device_facts.get(target).unwrap_or(&empty));
        if newly {
            self.request_machine_kit_read(target);
        }
        self.bring_recent_device_tabs(target, &mut session);
        self.rename_saved_device_checkouts(target, &session);
        let mut dropped_moves = Vec::new();
        self.place_device_strips(target, &mut session, &mut dropped_moves);
        if !dropped_moves.is_empty() {
            self.report_dropped_tab_moves(dropped_moves);
        }
        let Some(index) = self
            .snapshot
            .status
            .remote
            .iter()
            .position(|status| status.target_id == target)
        else {
            return false;
        };
        let status = &mut self.snapshot.status.remote[index];
        let mut changed = false;
        if status.catalog != catalog {
            status.catalog = catalog;
            changed = true;
        }
        if status.session.as_ref() != Some(&session) {
            let before = status.session.replace(session);
            // Rows regrouped from the engine's raw session carry no lineage, which
            // only the pass across every machine derives; a subtree close
            // waits on it, so the session is never published without it.
            self.refresh_agent_lineage();
            changed |= self.snapshot.status.remote[index].session != before;
        }
        if changed {
            self.refresh_agent_sessions();
            self.reconcile_node_agent_topology(target);
            self.prune_device_view_callers(target);
            self.repoint_device_editor_tabs(target);
            // A device Workspace in front waited for its catalog to bring
            // its View tabs back.
            self.restore_front_when_ready();
        }
        changed |= self.place_grouped_spawns(unix_milliseconds());
        self.refresh_start_profile_catalog();
        changed |= self.refresh_browser_inventory_scope();
        changed
    }

    /// A device tab the engine no longer lists loses its View bookmark (D-11).
    pub(super) fn device_catalog_ready(&self, target: &str) -> bool {
        self.snapshot
            .status
            .remote
            .iter()
            .find(|status| status.target_id == target)
            .is_some_and(|status| {
                status.catalog.state == crate::model::DeviceCatalogState::Ready
                    && status.catalog.refused.is_empty()
            })
    }

    /// Only an answered catalog can prove that an empty registered checkout
    /// has no tabs: while grouping is unresolved it is a placeholder.
    pub(super) fn prune_device_view_callers(&mut self, target: &str) {
        let empty_authoritative = self.device_catalog_ready(target);
        let Some(session) = self
            .snapshot
            .status
            .remote
            .iter()
            .find(|status| status.target_id == target)
            .and_then(|status| status.session.as_ref())
        else {
            return;
        };
        let listed: Vec<(workspace_view::WorkspaceKey, Vec<String>)> = session
            .workspaces
            .iter()
            .flat_map(|project| {
                project.checkouts.iter().map(|checkout| {
                    (
                        (project.device_id.clone(), checkout.path.clone()),
                        checkout
                            .tabs
                            .iter()
                            .filter_map(|tab| tab.id.clone())
                            .collect::<Vec<_>>(),
                    )
                })
            })
            .filter(|(_, tabs)| !tabs.is_empty() || empty_authoritative)
            .collect();
        let mut pruned = false;
        for (key, tabs) in &listed {
            let tabs: Vec<&str> = tabs.iter().map(String::as_str).collect();
            pruned |= self.prune_view_callers(key, &tabs);
        }
        pruned |= self.end_pairs_of_gone_panes();
        if pruned {
            self.persist_workspace_views();
        }
    }

    /// Carries folds saved under a device checkout's old, workspace-keyed id
    /// over to its folder-keyed id (`device_catalog::legacy_checkout_ids`); a
    /// device's selection is not saved (`ui_state.focused_checkout_id` holds
    /// only this machine's), since the device's own engine focus picks it.
    fn rename_saved_device_checkouts(&mut self, target: &str, session: &RemoteSessionSnapshot) {
        let Some(raw) = self.device_raw_sessions.get(target) else {
            return;
        };
        let ui = &self.snapshot.ui_state;
        let saved = ui
            .expanded_checkout_ids
            .iter()
            .chain(&ui.collapsed_checkout_ids);
        let renamed = device_catalog::legacy_checkout_ids(
            target,
            raw,
            session,
            &ui.workspace_registrations,
            saved,
        );
        if renamed.is_empty() {
            return;
        }
        let rename = |id: &mut String| {
            if let Some(new) = renamed.get(id.as_str()) {
                *id = new.clone();
            }
        };
        let ui = &mut self.snapshot.ui_state;
        ui.expanded_checkout_ids.iter_mut().for_each(rename);
        ui.collapsed_checkout_ids.iter_mut().for_each(rename);
        ui.expanded_checkout_ids.sort();
        ui.expanded_checkout_ids.dedup();
        ui.collapsed_checkout_ids.sort();
        ui.collapsed_checkout_ids.dedup();
        crate::diagnostic!(serde_json::json!({
            "component": "device_catalog",
            "kind": "catalog.checkout_ids_renamed",
            "target": target,
            "count": renamed.len(),
        }));
        self.persist_current_ui_state();
    }

    /// Remembers the tab the device's engine has in focus under the checkout
    /// holding it, and makes each checkout's remembered tab, while it still
    /// exists, the one its row brings forward; the grouping's own choice is
    /// the fallback for a checkout with nothing remembered.
    fn bring_recent_device_tabs(&mut self, target: &str, session: &mut RemoteSessionSnapshot) {
        let recent = self
            .device_recent_tabs
            .entry(target.to_owned())
            .or_default();
        if let (Some(checkout), Some(tab)) = (
            session.focused_checkout_id.as_ref(),
            session.focused_tab_id.as_ref(),
        ) {
            recent.insert(checkout.clone(), tab.clone());
        }
        let listed = session
            .workspaces
            .iter()
            .flat_map(|project| project.checkouts.iter())
            .map(|checkout| checkout.id.as_str())
            .collect::<HashSet<_>>();
        recent.retain(|checkout, _| listed.contains(checkout.as_str()));
        for checkout in session
            .workspaces
            .iter_mut()
            .flat_map(|project| project.checkouts.iter_mut())
        {
            let Some(tab) = recent.get(&checkout.id).filter(|tab| {
                checkout
                    .tabs
                    .iter()
                    .any(|listed| listed.id.as_ref() == Some(*tab))
            }) else {
                continue;
            };
            checkout.active_tab_id = Some(tab.clone());
            session
                .active_tab_ids
                .insert(checkout.id.clone(), tab.clone());
        }
    }

    /// A file tab names its checkout's project; grouping moves a checkout
    /// into a project, so its tabs follow it there.
    fn repoint_device_editor_tabs(&mut self, target: &str) {
        let Some(session) = self
            .snapshot
            .status
            .remote
            .iter()
            .find(|status| status.target_id == target)
            .and_then(|status| status.session.as_ref())
        else {
            return;
        };
        let owners = session
            .workspaces
            .iter()
            .flat_map(|workspace| {
                workspace
                    .checkouts
                    .iter()
                    .map(|checkout| (checkout.id.clone(), workspace.id.clone()))
            })
            .collect::<HashMap<_, _>>();
        for tab in &mut self.snapshot.editor.tabs {
            if let Some(owner) = owners.get(&tab.checkout_id)
                && &tab.workspace_id != owner
            {
                tab.workspace_id = owner.clone();
            }
        }
    }

    /// Asks the device's helper for the facts of every directory its session
    /// names that has no answer yet, unless a request is already running.
    pub(super) fn request_device_facts(&mut self, target: &str) -> bool {
        let Some(raw) = self.device_raw_sessions.get(target) else {
            return false;
        };
        let known = self.device_facts.get(target);
        // One request at a time; and a helper that could not be reached is
        // not asked again on every session sync, only when a connection is
        // established (`reread_device_facts`).
        if known.is_some_and(|facts| facts.in_flight.is_some() || facts.unavailable.is_some()) {
            return self.refresh_device_catalog(target);
        }
        let registered = self
            .snapshot
            .ui_state
            .workspace_registrations
            .iter()
            .filter(|registration| registration.device_id == target)
            .map(|registration| registration.path.clone());
        let needed = device_catalog::needed_paths(raw)
            .into_iter()
            .chain(registered)
            .collect::<BTreeSet<_>>();
        let missing = needed
            .iter()
            .filter(|path| {
                known.is_none_or(|facts| facts.reread || !facts.facts.contains_key(*path))
            })
            .cloned()
            .collect::<Vec<_>>();
        if let Some(entry) = self.device_facts.get_mut(target)
            && entry.facts.len() > MAX_KNOWN_PATHS
        {
            let known = entry.facts.len();
            entry.facts.retain(|path, _| needed.contains(path));
            if entry.facts.len() < known {
                crate::diagnostic!(serde_json::json!({
                    "component": "device_catalog",
                    "kind": "catalog.facts_pruned",
                    "target": target,
                    "known": known,
                    "kept": entry.facts.len(),
                }));
            }
        }
        if missing.is_empty() {
            return self.refresh_device_catalog(target);
        }
        if self.device_host_connecting(target) {
            return self.refresh_device_catalog(target);
        }
        let channel = match self.node_link(target) {
            Ok(channel) => channel,
            Err(_) if self.device_host_connecting(target) => {
                return self.refresh_device_catalog(target);
            }
            Err(reason) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "device_catalog",
                    "kind": "catalog.unavailable",
                    "target": target,
                    "reason": reason,
                }));
                self.device_facts
                    .entry(target.to_owned())
                    .or_default()
                    .unavailable = Some(reason);
                return self.refresh_device_catalog(target);
            }
        };
        let generation = self.device_host_generation(target);
        let entry = self.device_facts.entry(target.to_owned()).or_default();
        entry.in_flight = Some(generation);
        entry.unavailable = None;
        entry.reread = false;
        crate::diagnostic!(serde_json::json!({
            "component": "device_catalog",
            "kind": "catalog.facts_requested",
            "target": target,
            "generation": generation,
            "paths": missing.len(),
        }));
        let Some(context) = self.worker_context.clone() else {
            let (answers, failure) = ask_facts(channel.as_ref(), &missing);
            return self.ingest_device_facts(target, generation, answers, failure);
        };
        let device = target.to_owned();
        let spawned = thread::Builder::new()
            .name("hide-core-device-catalog".to_owned())
            .spawn(move || {
                let (answers, failure) = ask_facts(channel.as_ref(), &missing);
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                let changed = {
                    let mut guard = lock(&runtime);
                    guard.ingest_device_facts(&device, generation, answers, failure)
                };
                drop(runtime);
                if changed {
                    context.notifier.notify();
                }
            });
        if let Err(error) = spawned {
            let entry = self.device_facts.entry(target.to_owned()).or_default();
            entry.in_flight = None;
            let reason = format!("The catalog reader could not start: {error}");
            crate::diagnostic!(serde_json::json!({
                "component": "device_catalog",
                "kind": "catalog.unavailable",
                "target": target,
                "reason": reason,
            }));
            entry.unavailable = Some(reason);
        }
        self.refresh_device_catalog(target)
    }

    /// The helper answered. An answer from a connection that has since been
    /// replaced is dropped; the new connection asks again.
    pub(super) fn ingest_device_facts(
        &mut self,
        target: &str,
        generation: u64,
        answers: FactAnswers,
        failure: Option<String>,
    ) -> bool {
        let Some(entry) = self.device_facts.get_mut(target) else {
            return false;
        };
        if entry.in_flight != Some(generation) {
            return false;
        }
        entry.in_flight = None;
        let answered = answers.len();
        for (path, fact) in answers {
            entry.facts.insert(path, fact);
        }
        entry.unavailable = failure.clone();
        crate::diagnostic!(serde_json::json!({
            "component": "device_catalog",
            "kind": "catalog.facts_answered",
            "target": target,
            "generation": generation,
            "answered": answered,
            "failure": failure,
        }));
        let mut changed = self.refresh_device_catalog(target);
        self.open_registration_terminals(target);
        // The session may have named new directories while this ran.
        if failure.is_none() {
            changed |= self.request_device_facts(target);
            changed |= self.request_device_worktrees(target, false);
        }
        changed
    }

    /// Reads the worktrees of the device's Git repositories through its
    /// helper: every repository when `all` (after a worktree was created or
    /// removed there, or a new connection), otherwise the ones not read yet
    /// and the ones its Git watch saw change, those once
    /// [`crate::worktrees::WATCH_READ_SPACING`] has passed since the last
    /// read landed (the fetch pump's tick starts them then,
    /// `retry_device_reads`). One read at a time; a request during it runs
    /// one more after it.
    pub(super) fn request_device_worktrees(&mut self, target: &str, all: bool) -> bool {
        self.request_device_worktrees_at(target, all, std::time::Instant::now())
    }

    fn request_device_worktrees_at(
        &mut self,
        target: &str,
        all: bool,
        now: std::time::Instant,
    ) -> bool {
        let Some(session) = self
            .snapshot
            .status
            .remote
            .iter()
            .find(|status| status.target_id == target)
            .and_then(|status| status.session.as_ref())
        else {
            return false;
        };
        let roots = device_catalog::git_roots(session);
        let entry = self.device_worktrees.entry(target.to_owned()).or_default();
        if entry.projects.len() > MAX_KNOWN_PATHS {
            let known = entry.projects.len();
            entry.projects.retain(|root, _| roots.contains(root));
            if entry.projects.len() < known {
                // A listed clone's retained identity belongs to that
                // catalog entry. Unlisted origins are owned by the spawn.
                self.mission_folder_reads.retain(|folder| {
                    folder.device != target
                        || folder.origin.is_some()
                        || entry.projects.contains_key(&folder.root)
                });
                crate::diagnostic!(serde_json::json!({
                    "component": "device_catalog",
                    "kind": "catalog.worktrees_pruned",
                    "target": target,
                    "known": known,
                    "kept": entry.projects.len(),
                }));
            }
        }
        let all = all || entry.reread;
        entry.stale.retain(|root| roots.contains(root));
        if entry.in_flight.is_some() {
            entry.again |= all || roots.iter().any(|root| !entry.projects.contains_key(root));
            return false;
        }
        let spaced = entry.landed_at.is_none_or(|at| {
            now.saturating_duration_since(at) >= crate::worktrees::WATCH_READ_SPACING
        });
        let wanted = roots
            .into_iter()
            .filter(|root| {
                all || !entry.projects.contains_key(root) || (spaced && entry.stale.contains(root))
            })
            .collect::<Vec<_>>();
        if wanted.is_empty() {
            return false;
        }
        // A repository read only because its Git watch saw a change keeps the
        // measurement of every worktree whose inputs did not move; a new
        // connection, a created or removed worktree and a first read measure
        // every worktree.
        let reuse: BTreeSet<String> = wanted
            .iter()
            .filter(|root| !all && entry.projects.contains_key(*root))
            .cloned()
            .collect();
        // The chosen base and GitHub's default branch, by repository.
        let bases: BTreeMap<_, _> = wanted
            .iter()
            .map(|root| {
                (
                    root.clone(),
                    (
                        crate::project_settings::base_choice(
                            &self.snapshot.ui_state.project_settings,
                            &self.snapshot.ui_state.project_base_branches,
                            target,
                            root,
                        )
                        .map(str::to_owned),
                        self.device_github
                            .get(target)
                            .and_then(|github| github.project(root))
                            .and_then(|project| project.default_branch().map(str::to_owned)),
                    ),
                )
            })
            .collect();
        let Ok(channel) = self.node_link(target) else {
            return false;
        };
        // Branch notes link a node's checkouts to their issues (D-29); a
        // device this core dials keeps its issues there, so none is asked.
        let notes = self
            .link_origin(target)
            .is_some_and(LinkOrigin::reports_own_facts);
        let generation = self.device_host_generation(target);
        let entry = self.device_worktrees.entry(target.to_owned()).or_default();
        entry.in_flight = Some(generation);
        entry.again = false;
        entry.reread = false;
        entry.stale.retain(|root| !wanted.contains(root));
        let Some(context) = self.worker_context.clone() else {
            let answer = ask_worktrees(channel.as_ref(), target, &wanted, &reuse, &bases, notes);
            return self.ingest_device_worktrees(target, generation, answer);
        };
        let device = target.to_owned();
        let spawned = thread::Builder::new()
            .name("hide-core-device-worktrees".to_owned())
            .spawn(move || {
                let answer =
                    ask_worktrees(channel.as_ref(), &device, &wanted, &reuse, &bases, notes);
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                let changed = lock(&runtime).ingest_device_worktrees(&device, generation, answer);
                drop(runtime);
                if changed {
                    context.notifier.notify();
                }
            });
        if let Err(error) = spawned {
            let entry = self.device_worktrees.entry(target.to_owned()).or_default();
            entry.in_flight = None;
            entry.reread |= all;
            entry.retry_at = Some(std::time::Instant::now() + DEVICE_READ_RETRY);
            entry.unavailable = Some(format!("The worktree reader could not start: {error}"));
        }
        false
    }

    /// The helper answered for the device's repositories. An answer from a
    /// connection that has since been replaced is dropped.
    pub(super) fn ingest_device_worktrees(
        &mut self,
        target: &str,
        generation: u64,
        answer: WorktreesAnswer,
    ) -> bool {
        let WorktreesAnswer {
            mut answers,
            notes,
            failure,
        } = answer;
        // A device's origin is named by this core's registered hosts.
        for project in answers
            .iter_mut()
            .filter_map(|(_, project)| project.as_mut())
        {
            project.repository = project
                .origin_url
                .as_deref()
                .and_then(|origin| crate::worktrees::origin_repository(self.code_hosts, origin));
        }
        let Some(entry) = self.device_worktrees.get_mut(target) else {
            return false;
        };
        if entry.in_flight != Some(generation) {
            return false;
        }
        entry.in_flight = None;
        if std::mem::take(&mut entry.discard_answer) {
            entry.again = false;
            return self.request_device_worktrees(target, true);
        }
        entry.landed_at = Some(std::time::Instant::now());
        entry.landed += 1;
        // Only an accepted generation may retire an old host answer.
        // Compare against the previous list before replacing its entries.
        for (root, project) in &answers {
            if project.is_some() || self.project_worktrees_on(target, root).is_some() {
                self.observe_device_repository(
                    target,
                    root,
                    project.as_ref().and_then(|row| row.repository.as_deref()),
                    project.is_some(),
                );
            }
        }
        let entry = self
            .device_worktrees
            .get_mut(target)
            .expect("the accepted device read");
        for (root, project) in answers {
            match project {
                Some(project) => {
                    crate::worktrees::log_new_failures(
                        Some(target),
                        entry.projects.get(&root),
                        &project,
                    );
                    entry.projects.insert(root, project);
                }
                None => {
                    entry.notes.remove(&root);
                    entry.projects.remove(&root);
                }
            }
        }
        for (root, read) in notes {
            match read {
                Some(read) => {
                    entry.notes.insert(root, read);
                }
                None => {
                    entry.notes.remove(&root);
                }
            }
        }
        entry
            .notes
            .retain(|root, _| entry.projects.contains_key(root));
        // A link that keeps failing is logged when it starts failing or
        // its reason changes, not on every retry.
        if let Some(reason) = failure.as_deref()
            && entry.unavailable != failure
        {
            crate::diagnostic!(serde_json::json!({
                "component": "device_worktrees",
                "kind": "worktrees.read_failed",
                "target": target,
                "generation": generation,
                "message": reason,
            }));
        }
        // A failed read may have carried a change the Git watch reported;
        // every repository is read again after a pause, not in a loop.
        entry.retry_at = failure
            .is_some()
            .then(|| std::time::Instant::now() + DEVICE_READ_RETRY);
        entry.reread |= failure.is_some();
        entry.unavailable = failure;
        let again = std::mem::take(&mut entry.again);
        let stale = !entry.stale.is_empty();
        self.advance_disk_sweep(Some(target));
        let mut changed = self.refresh_device_catalog(target);
        // A change the device's Git watch saw during this read is read now.
        if again || stale {
            changed |= self.request_device_worktrees(target, again);
        }
        changed | self.settle_awaited_worktrees()
    }

    /// Each connected device's repositories its Git watch follows, by the
    /// common directory the device's own read named, with the device's
    /// link; `None` while no window is attached, when the watches rest.
    pub(crate) fn device_git_watch_sets(&self) -> Option<Vec<crate::worktrees::DeviceWatchSet>> {
        if !self.ui_attached {
            return None;
        }
        let mut sets: Vec<_> = self
            .device_worktrees
            .iter()
            .filter_map(|(device, entry)| {
                let (_, link) = self.linked_node(device).ok()?;
                let projects: BTreeMap<PathBuf, PathBuf> = entry
                    .projects
                    .iter()
                    .filter_map(|(root, project)| {
                        Some((
                            PathBuf::from(root),
                            PathBuf::from(project.shared_git_path.as_ref()?),
                        ))
                    })
                    .collect();
                (!projects.is_empty()).then(|| (device.clone(), link, projects))
            })
            .collect();
        sets.sort_by(|left, right| left.0.cmp(&right.0));
        Some(sets)
    }

    /// Reads again each device whose last read failed and whose pause is
    /// over, every repository, never more often than `DEVICE_READ_RETRY`,
    /// and each device whose Git watch saw a change once the spacing since
    /// its last read has passed; one read per device, while a window is
    /// attached.
    pub(crate) fn retry_device_reads(&mut self, now: std::time::Instant) -> bool {
        if !self.ui_attached {
            return false;
        }
        let due: Vec<(String, bool)> = self
            .device_worktrees
            .iter_mut()
            .filter(|(_, entry)| {
                entry.in_flight.is_none()
                    && (entry.retry_at.is_some_and(|at| at <= now) || !entry.stale.is_empty())
            })
            .map(|(device, entry)| {
                let retry = entry.retry_at.is_some_and(|at| at <= now);
                if retry {
                    entry.retry_at = None;
                }
                (device.clone(), retry)
            })
            .collect();
        due.into_iter().fold(false, |changed, (device, all)| {
            changed | self.request_device_worktrees_at(&device, all, now)
        })
    }

    /// The device's Git watch saw `roots` change: they are read again.
    pub(crate) fn device_git_changed(&mut self, device: &str, roots: Vec<PathBuf>) -> bool {
        let Some(entry) = self.device_worktrees.get_mut(device) else {
            return false;
        };
        entry.stale.extend(
            roots
                .into_iter()
                .map(|root| root.to_string_lossy().into_owned()),
        );
        self.request_device_worktrees(device, false)
    }

    /// A new helper connection answers afresh: a branch or a checkout may
    /// have moved while none was connected. What the last connection
    /// answered stays until the new answer replaces it, so the device's
    /// panes keep their checkout across a reconnect: a pane's `hide` command
    /// is bound to its checkout when it starts and refused if that changed
    /// before it ran, and a regrouping that would undo itself a moment later
    /// is no change. An answer the old connection still owes is dropped.
    pub(super) fn reread_device_facts(&mut self, target: &str) -> bool {
        if let Some(entry) = self.device_facts.get_mut(target) {
            entry.in_flight = None;
            entry.unavailable = None;
            entry.reread = true;
        }
        if let Some(entry) = self.device_worktrees.get_mut(target) {
            entry.in_flight = None;
            entry.unavailable = None;
            entry.again = false;
            entry.reread = true;
        }
        // Each read runs once the device's session is here to name what it
        // reads, whichever of the two arrives first.
        let changed = self.request_device_facts(target);
        changed | self.request_device_worktrees(target, true)
    }

    /// Forgets what the device's engine reported and the tabs Hide created
    /// there. What its helper answered about its directories stays: a Retry
    /// connects to the same device again, and that connection asks again
    /// (`reread_device_facts`), so meanwhile the device's panes keep their
    /// checkouts. Removing the device, or a helper answering as another
    /// machine, forgets those answers too (`forget_device_directories`).
    pub(super) fn forget_device_catalog(&mut self, target: &str) {
        self.device_raw_sessions.remove(target);
        self.unconfirmed_node_issue_tokens.remove(target);
        self.device_recent_tabs.remove(target);
        self.created_device_tabs
            .retain(|(owner, _), _| owner != target);
        self.registration_terminals
            .retain(|wanted| wanted.target != target);
    }

    /// The device was removed, or another machine answers its address:
    /// nothing its helper answered is kept.
    pub(super) fn forget_device_directories(&mut self, target: &str) {
        self.device_facts.remove(target);
        self.device_worktrees.remove(target);
        self.device_homes.remove(target);
    }
}

use hide_node_link::worktrees::WORKTREES_TIMEOUT;

/// How long a device whose repository read failed waits before every
/// repository is read again.
const DEVICE_READ_RETRY: Duration = Duration::from_secs(30);

/// What one read of a device's repositories answered.
pub(super) struct WorktreesAnswer {
    pub answers: Vec<(String, Option<crate::model::ProjectWorktreesSnapshot>)>,
    /// Each repository's branch notes, `None` where its config could not be
    /// read; empty when the node could not be asked.
    pub notes: Vec<(String, Option<BranchNotes>)>,
    pub failure: Option<String>,
}

type BranchNotes = std::collections::BTreeMap<String, hide_node_link::catalog::BranchNote>;

/// Reads each repository of device `target` in turn, then, when `notes`,
/// every one's branch notes in one `Call::PathFacts`; a refusal is that
/// repository's answer (no rows), a connection failure stops the batch with
/// the reason and asks no notes over the lost link. Notes that cannot be
/// read leave the issue a branch names unread, which is logged, not failed.
fn ask_worktrees(
    channel: &dyn crate::node_access::NodeLink,
    target: &str,
    roots: &[String],
    reuse: &BTreeSet<String>,
    bases: &BTreeMap<String, (Option<String>, Option<String>)>,
    notes: bool,
) -> WorktreesAnswer {
    let (answers, failure) = ask_repositories(channel, roots, reuse, bases);
    if !notes || failure.is_some() {
        return WorktreesAnswer {
            answers,
            notes: Vec::new(),
            failure,
        };
    }
    let notes = match crate::workspace::PathIndex::ask(
        channel,
        answers.iter().map(|(root, _)| root.clone()).collect(),
    ) {
        Ok(index) => answers
            .iter()
            .map(|(root, _)| (root.clone(), index.branch_notes(root).cloned()))
            .collect(),
        Err(error) => {
            crate::diagnostic!(serde_json::json!({
                "component": "device_worktrees",
                "kind": "branch_notes.read_failed",
                "target": target,
                "message": error,
            }));
            Vec::new()
        }
    };
    WorktreesAnswer {
        answers,
        notes,
        failure,
    }
}

fn ask_repositories(
    channel: &dyn crate::node_access::NodeLink,
    roots: &[String],
    reuse: &BTreeSet<String>,
    bases: &BTreeMap<String, (Option<String>, Option<String>)>,
) -> (
    Vec<(String, Option<crate::model::ProjectWorktreesSnapshot>)>,
    Option<String>,
) {
    let mut answers = Vec::new();
    for root in roots {
        match call_as::<Option<hide_node_link::worktrees::RepositoryWorktrees>>(
            channel,
            hide_node_link::protocol::Call::Worktrees {
                path: root.clone(),
                bases: Default::default(),
                base_override: bases.get(root).and_then(|base| base.0.clone()),
                remote_default: bases.get(root).and_then(|base| base.1.clone()),
                reuse_unchanged: reuse.contains(root),
                remeasure: Vec::new(),
            },
            WORKTREES_TIMEOUT,
        ) {
            Ok(facts) => {
                answers.push((root.clone(), facts.map(crate::worktrees::project_snapshot)))
            }
            Err(LinkError::Refused(error)) => {
                answers.push((
                    root.clone(),
                    Some(crate::model::ProjectWorktreesSnapshot {
                        root_path: root.clone(),
                        unavailable_reason: Some(error.message),
                        ..Default::default()
                    }),
                ));
            }
            Err(error) => return (answers, Some(error.to_string())),
        }
    }
    (answers, None)
}

/// Asks for each directory in turn. A refusal is that directory's answer; a
/// connection failure stops the batch, and the directories not reached stay
/// unanswered with the reason.
fn ask_facts(
    channel: &dyn crate::node_access::NodeLink,
    paths: &[String],
) -> (FactAnswers, Option<String>) {
    let mut answers = Vec::new();
    for path in paths {
        match call_as::<ProjectFacts>(
            channel,
            hide_node_link::protocol::Call::Project { path: path.clone() },
            FACTS_TIMEOUT,
        ) {
            Ok(facts) => answers.push((path.clone(), Fact::Known(facts))),
            Err(LinkError::Refused(error)) => {
                answers.push((path.clone(), Fact::Refused(error.message)));
            }
            Err(error) => return (answers, Some(error.to_string())),
        }
    }
    (answers, None)
}

pub(super) const REGISTRABLE_TIMEOUT: Duration = Duration::from_secs(15);

use super::project_open::Forward;

impl Runtime {
    /// `create_workspace` on a device (B23, B24): the device's helper judges
    /// the folder against that device's home, and a folder outside it against
    /// the operator's confirmation of that path (PRD wsl-device D-10), and
    /// names the project it belongs to; the registration is that project, and
    /// it is listed with or without an engine workspace there. Nothing is
    /// created on the device.
    pub(super) fn create_device_registration(
        &mut self,
        device: &str,
        path: String,
        label: String,
        confirmed_outside_home: Option<String>,
        temporary: Option<crate::model::TemporaryProject>,
    ) -> bool {
        let channel = match self.node_link(device) {
            Ok(channel) => channel,
            Err(message) => {
                self.set_error(
                    "workspace.create_unavailable",
                    format!("Adding a project on this device needs its connection: {message}"),
                    true,
                );
                self.settle_project_open(
                    device,
                    &path,
                    Err("workspace.create_unavailable"),
                    Forward::No,
                );
                return true;
            }
        };
        let requested = path.clone();
        let ask = move || {
            call_as::<hide_node_link::register::Registrable>(
                channel.as_ref(),
                hide_node_link::protocol::Call::Registrable {
                    path: path.clone(),
                    confirmed_outside_home: confirmed_outside_home.clone(),
                },
                REGISTRABLE_TIMEOUT,
            )
            .map_err(|error| {
                let (confirm, home) = match &error {
                    LinkError::Refused(refused) => (refused.confirm.clone(), refused.home),
                    _ => (None, false),
                };
                (
                    registration_refusal_kind(&error),
                    error.to_string(),
                    confirm,
                    home,
                )
            })
        };
        let Some(context) = self.worker_context.clone() else {
            let answer = ask();
            return self.ingest_device_registration(device, &requested, label, temporary, answer);
        };
        let (target, folder) = (device.to_owned(), requested.clone());
        let spawned = thread::Builder::new()
            .name("hide-core-device-registration".to_owned())
            .spawn(move || {
                let answer = ask();
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                let changed = {
                    let mut guard = lock(&runtime);
                    guard.ingest_device_registration(&target, &folder, label, temporary, answer)
                };
                drop(runtime);
                if changed {
                    context.notifier.notify();
                }
            });
        if let Err(error) = spawned {
            self.set_error(
                "workspace.create_worker_failed",
                format!("The registration worker could not be started: {error}"),
                true,
            );
            self.settle_project_open(
                device,
                &requested,
                Err("workspace.create_worker_failed"),
                Forward::No,
            );
        }
        true
    }

    /// Create new project on a device (PRD device-add-project D-07, B19):
    /// a worker asks the device's node to judge and make the folder and its
    /// repository (`checkout_owner::open::make_device_project`), and the
    /// folder it made is registered as any folder on that device is
    /// (`create_device_registration`), so its first terminal opens there.
    pub(super) fn create_device_project(
        &mut self,
        device: &str,
        path: String,
        label: String,
    ) -> bool {
        let channel = match self.node_link(device) {
            Ok(channel) => channel,
            Err(message) => {
                self.set_error(
                    "workspace.create_unavailable",
                    format!("Creating a project on this device needs its connection: {message}"),
                    true,
                );
                return true;
            }
        };
        let Some(context) = self.worker_context.clone() else {
            let made = crate::checkout_owner::open::make_device_project(channel.as_ref(), &path);
            return self.settle_device_project(device, &path, label, made);
        };
        let (target, requested) = (device.to_owned(), path.clone());
        let spawned = thread::Builder::new()
            .name("hide-core-device-project".to_owned())
            .spawn(move || {
                let made =
                    crate::checkout_owner::open::make_device_project(channel.as_ref(), &path);
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                let changed = lock(&runtime).settle_device_project(&target, &path, label, made);
                drop(runtime);
                if changed {
                    context.notifier.notify();
                }
            });
        if let Err(error) = spawned {
            self.set_error(
                "workspace.create_worker_failed",
                format!("The project creation worker could not be started: {error}"),
                true,
            );
            crate::diagnostic!(serde_json::json!({
                "component": "registration", "kind": "create.device_project_worker_failed",
                "target": device, "path_len": requested.len(),
            }));
        }
        true
    }

    /// The device's answer to a new project: the folder it made is
    /// registered there, and a refusal is shown by its kind, as one on this
    /// machine is.
    fn settle_device_project(
        &mut self,
        device: &str,
        requested: &str,
        label: String,
        made: Result<
            hide_node_link::project::ProjectCreated,
            crate::checkout_owner::open::WorkspaceCreationFailure,
        >,
    ) -> bool {
        if !self.device_hosts.contains_key(device) {
            crate::diagnostic!(serde_json::json!({
                "component": "registration", "kind": "create.device_gone",
                "target": device,
            }));
            return false;
        }
        match made {
            Ok(created) => {
                if let Some(git_error) = created.git_error {
                    crate::diagnostic!(serde_json::json!({
                        "component": "registration", "kind": "create.device_git_init_failed",
                        "target": device, "message": git_error,
                    }));
                }
                self.create_device_registration(device, created.path, label, None, None)
            }
            Err(failure) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "registration", "kind": "create.device_project_refused",
                    "target": device, "reason": failure.kind, "message": failure.message,
                }));
                self.set_error(failure.kind, failure.message, false);
                self.settle_project_open(device, requested, Err(failure.kind), Forward::No);
                true
            }
        }
    }

    /// `requested` is the folder as the request named it, which a
    /// `hide <path>` waiting on it is found by (`settle_project_open`).
    pub(super) fn ingest_device_registration(
        &mut self,
        device: &str,
        requested: &str,
        label: String,
        temporary: Option<crate::model::TemporaryProject>,
        answer: Result<hide_node_link::register::Registrable, RegistrationRefusal>,
    ) -> bool {
        // A device removed while its helper judged the folder takes no
        // registration from that late answer.
        // Removing a device forgets its host (`forget_device_host`).
        if !self.device_hosts.contains_key(device) {
            crate::diagnostic!(serde_json::json!({
                "component": "registration", "kind": "create.device_gone",
                "target": device,
            }));
            self.settle_project_open(device, requested, Err("device_unknown"), Forward::No);
            return false;
        }
        let registrable = match answer {
            Ok(registrable) => registrable,
            Err((kind, message, confirm, home)) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "registration", "kind": "create.refused",
                    "target": device, "message": message,
                }));
                self.set_error(kind, message, false);
                if let Some(error) = self.snapshot.status.last_error.as_mut() {
                    error.confirm = confirm;
                    error.home = home;
                }
                self.settle_project_open(device, requested, Err(kind), Forward::No);
                return true;
            }
        };
        let id = device_catalog::project_id(device, Path::new(&registrable.root));
        let path = registrable.root.clone();
        if self
            .snapshot
            .ui_state
            .workspace_registrations
            .iter()
            .any(|registration| registration.id == id)
        {
            // Registering the same project again reaches the same state;
            // only a read of what it brought forward is news. The operator
            // adding a temporary project takes it as theirs.
            if temporary.is_none() {
                self.take_temporary_project(&id);
            }
            return self.settle_project_open(device, requested, Ok(()), Forward::Checkout);
        }
        let label = Some(label.trim())
            .filter(|label| !label.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                Path::new(&registrable.root)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| registrable.root.clone());
        self.snapshot
            .ui_state
            .workspace_registrations
            .push(crate::model::WorkspaceRegistration {
                primary_checkout_id: None,
                id: id.clone(),
                label,
                path: registrable.root,
                device_id: device.to_owned(),
                pinned: false,
                temporary: temporary.clone(),
            });
        self.persist_ui_state();
        crate::diagnostic!(serde_json::json!({
            "component": "registration", "kind": "workspace.registered",
            "target": device, "workspace_id": id,
        }));
        // A temporary project opens no terminal of its own, as on this
        // machine (`spawn_workspace_creation`).
        if temporary.is_none() {
            self.want_registration_terminal(device, &path);
        }
        self.request_device_facts(device);
        self.refresh_device_catalog(device);
        self.open_registration_terminals(device);
        // Its checkout waits for the helper's facts before a tab can open
        // there, so only the device comes forward now.
        self.settle_project_open(device, requested, Ok(()), Forward::Device);
        true
    }

    /// A project just registered on `device` opens on one terminal, as one
    /// on this machine does (`crate::checkout_owner::open::spawn_workspace_creation`): the request
    /// New tab sends, started by the registration rather than by a second
    /// event from the shell, once the device's helper has confirmed the
    /// folder (`request_device_facts`), since an unconfirmed checkout opens no
    /// tab. Nothing it reports reaches the operator's notice: a project that
    /// already has a tab, whose folder is not confirmed, or whose terminal is
    /// refused or fails stays registered on its start screen, and why is in
    /// the diagnostic log (design principle 13).
    fn want_registration_terminal(&mut self, device: &str, path: &str) {
        if self.registration_terminals.len() == REGISTRATION_TERMINAL_LIMIT
            && let Some(oldest) = self.registration_terminals.pop_front()
        {
            // A sent one's answer, when it comes, is the notice's like any other.
            self.push_diagnostic(
                "registration.terminal_limit",
                format!(
                    "{} on {} is no longer waited on for its first terminal",
                    oldest.path, oldest.target
                ),
            );
        }
        self.registration_terminals.push_back(RegistrationTerminal {
            target: device.to_owned(),
            path: path.to_owned(),
            request_id: None,
        });
    }

    /// Sends the terminal of each of `device`'s registrations whose checkout
    /// is now confirmed; one still waiting for the device's first session or
    /// for the helper's facts waits on.
    pub(super) fn open_registration_terminals(&mut self, device: &str) {
        let mut waiting = Vec::new();
        self.registration_terminals.retain(|wanted| {
            let take = wanted.target == device && wanted.request_id.is_none();
            if take {
                waiting.push(wanted.path.clone());
            }
            !take
        });
        for path in waiting {
            let checkout = self
                .catalog_workspaces()
                .filter(|workspace| workspace.device_id == device)
                .flat_map(|workspace| &workspace.checkouts)
                .find(|checkout| checkout.path == path)
                .map(|checkout| {
                    (
                        checkout.workspace_id.clone(),
                        checkout.id.clone(),
                        checkout.next_tab_label.clone(),
                        checkout.unconfirmed,
                        checkout.tabs.is_empty(),
                    )
                });
            let facts_unavailable = self
                .device_facts
                .get(device)
                .is_some_and(|facts| facts.in_flight.is_none() && facts.unavailable.is_some());
            let (workspace_id, checkout_id, label) = match checkout {
                // The device's session lists its checkouts, and a project
                // opened the moment the device answered is registered before
                // the first one arrives: it waits for that session
                // (`apply_remote_session`) rather than being judged on none.
                None if !self.device_raw_sessions.contains_key(device) => {
                    self.registration_terminals.push_back(RegistrationTerminal {
                        target: device.to_owned(),
                        path,
                        request_id: None,
                    });
                    continue;
                }
                None => {
                    self.skip_registration_terminal(device, &path, "its checkout is not listed");
                    continue;
                }
                Some((.., true, _)) if facts_unavailable => {
                    self.skip_registration_terminal(
                        device,
                        &path,
                        "the device's helper did not confirm the folder",
                    );
                    continue;
                }
                Some((.., true, _)) => {
                    self.registration_terminals.push_back(RegistrationTerminal {
                        target: device.to_owned(),
                        path,
                        request_id: None,
                    });
                    continue;
                }
                Some((.., false)) => {
                    self.skip_registration_terminal(device, &path, "it has a tab already");
                    continue;
                }
                Some((workspace_id, checkout_id, label, ..)) => (workspace_id, checkout_id, label),
            };
            let request_id = format!("registration-{}", unix_milliseconds());
            let sent = self.send_remote_terminal(
                RemoteControlPayload {
                    target_id: device.to_owned(),
                    request_id: request_id.clone(),
                    report_pane_focus_outcome: false,
                    // The device answers after its helper's facts, seconds
                    // later at times, when the window may be elsewhere: the
                    // terminal is there when the project is opened, and the
                    // window stays.
                    focus_device: false,
                    request: RemoteControlRequest::CreateTab {
                        workspace_id,
                        checkout_id: Some(checkout_id),
                        cwd: path.clone(),
                        label,
                        area_id: None,
                    },
                },
                REGISTRATION_TERMINAL_REPORT,
            );
            // One refused before it was sent has logged why already.
            if sent {
                self.registration_terminals.push_back(RegistrationTerminal {
                    target: device.to_owned(),
                    path,
                    request_id: Some(request_id),
                });
            }
        }
    }

    fn skip_registration_terminal(&mut self, device: &str, path: &str, reason: &str) {
        self.push_diagnostic(
            "registration.terminal_skipped",
            format!("{path} on {device} opens no terminal: {reason}"),
        );
    }

    /// How the answer to `request_id` on `target` reports a failure: to the
    /// log when it is a registration's terminal, which it stops being, since
    /// the answer is the last thing it reports.
    pub(super) fn registration_terminal_report(
        &mut self,
        target: &str,
        request_id: &str,
    ) -> FailureReport {
        let Some(index) = self.registration_terminals.iter().position(|wanted| {
            wanted.target == target && wanted.request_id.as_deref() == Some(request_id)
        }) else {
            return FailureReport::Notice;
        };
        self.registration_terminals.remove(index);
        REGISTRATION_TERMINAL_REPORT
    }
}

/// A terminal a device project's registration opens on its own
/// (`want_registration_terminal`), kept until the device answers it.
#[derive(Debug)]
pub(super) struct RegistrationTerminal {
    target: String,
    path: String,
    /// The request sent for it; `None` while its checkout waits for the
    /// device's helper to confirm the folder.
    request_id: Option<String>,
}

/// The registration terminals kept at once, waiting or sent.
const REGISTRATION_TERMINAL_LIMIT: usize = 16;

/// A registration terminal's failure, refused before it is sent or answered
/// as failed by the device, goes to the log under this kind.
const REGISTRATION_TERMINAL_REPORT: FailureReport = FailureReport::Log {
    kind: "registration.terminal_failed",
};

/// The `last_error` kind for a device's refusal of a folder to register, by
/// the helper's code: the shell words a missing folder, a file and a folder
/// outside the home folder as the same sentences this Mac's refusals use
/// (`create_workspace`'s `path_refused`), and the helper's sentence, with the
/// device's paths in it, is the diagnostic log's.
/// A device helper's refusal of a registration: the core's kind for it, the
/// helper's sentence for the diagnostic log, and the folder the helper asks
/// the operator about instead of the one sent (`HostError::confirm`).
type RegistrationRefusal = (&'static str, String, Option<String>, bool);

pub(super) fn registration_refusal_kind(error: &LinkError) -> &'static str {
    match error {
        LinkError::Refused(refused) => match refused.code {
            hide_node_link::ErrorCode::NotFound => "workspace.create_refused.not_found",
            hide_node_link::ErrorCode::NotADirectory => "workspace.create_refused.not_a_directory",
            hide_node_link::ErrorCode::OutsideRoot => "workspace.create_refused.outside_root",
            hide_node_link::ErrorCode::NeedsConfirmation => {
                "workspace.create_refused.needs_confirmation"
            }
            hide_node_link::ErrorCode::ProjectHoldsHome => {
                "workspace.create_refused.project_holds_home"
            }
            _ => "workspace.create_refused",
        },
        LinkError::NotConnected(_) => "workspace.create_unavailable",
        _ => "workspace.create_failed",
    }
}

//! Project Memory as a shell shows it in its lane's Memory tool (PRD
//! project-memory-v2 B16, B19-B24): the Project a shell opened Memory for
//! with `memory_open`, the operator's actions on it, one card in full and a
//! search.
//!
//! Memory is its own snapshot section, keyed by the Project a shell opens;
//! nothing here follows the focused checkout or the Overview's Sessions.
//! The Project's folder is read by the node of the machine that holds it:
//! this machine's or any linked device's (PRD core-host-node-move B14).
//! Every store read and write runs on a worker; the lock only starts it and
//! applies its answer.

use super::memory::project_identity;
use super::memory_analysis::MemoryChange;
use super::*;
use crate::model::{
    MemoryAction, MemoryAnalysisState, MemoryCardKind, MemoryCardSnapshot, MemoryPreviousSnapshot,
    MemoryQuestionSnapshot, MemoryRowSnapshot, MemorySearchSnapshot, MemorySnapshot,
    MemorySourceSnapshot, MemoryUnavailableSnapshot, ProjectMemorySnapshot,
};
use crate::recover::lock;
use hide_agent_hooks::HookStatus;
use hide_memory::{MemoryLifecycle, MemoryStore};
use serde_json::json;

/// The most bytes of a screen search, as `hide memory search` takes.
const SEARCH_LIMIT_BYTES: usize = crate::memory_command::SEARCH_LIMIT_BYTES;

/// The reads and the action behind Project Memory on screen.
#[derive(Default)]
pub(super) struct ProjectMemoryWork {
    /// The opened Project's folder, with the machine that holds it, while
    /// Memory keeps it.
    path: Option<(crate::node::NodeId, String)>,
    /// Memory's id for the opened Project, once a read resolved it.
    pub(super) project_id: Option<String>,
    /// The Project whose Memory the running action turns off with the whole
    /// of its Hide AI (`memory_turned_off_with_hide_ai`).
    head_off: Option<String>,
    /// The opened Project's own switch as the last read found it, whatever
    /// the one for every project says.
    pub(super) row_on: bool,
    /// The card shown in full and the screen's search words.
    expanded: Option<u64>,
    search: Option<String>,
    reads: ReadFence,
    /// The catalog Project an action runs for, with the action.
    pub(super) action: Option<(String, MemoryAction)>,
    failure: Option<(String, MemoryAction)>,
    /// The Project whose Memory turns on once the hook update its switch
    /// started lands, by catalog Project.
    enable_after_hook_update: Option<String>,
    /// The Project whose switch was pressed before this Mac's hooks were
    /// first read, shown pending; the press runs again once they are, or is
    /// refused if the read fails (issue 1086). One at a time: a press for
    /// another Project meanwhile is refused as busy.
    enable_after_hook_read: Option<String>,
    /// The tracker of the cards on their way into the repository.
    pub(super) promotions: super::memory_promotion::PromotionTracking,
    /// The 제안 rows' presses on cards, from the press until a read shows
    /// what each did.
    pub(super) presses: super::suggestion_memory::RowPresses,
}

/// One read in flight and at most one waiting; a read whose generation is
/// behind never lands.
#[derive(Default)]
struct ReadFence {
    generation: u64,
    in_flight: bool,
    waiting: bool,
    /// Reads failed in a row, and when the next one runs: a store a writer
    /// holds for a moment answers `database is locked`, and the list a write
    /// changed must not stay as it was until something else reads it.
    failures: u32,
    retry_at_unix_ms: Option<u64>,
}

/// Reads tried again after a failed one before Memory says it is
/// unreadable, each after twice the wait of the one before.
const READ_RETRIES: u32 = 3;
const READ_RETRY_FIRST_MS: u64 = 1_000;

impl ReadFence {
    /// Starts a read now, or leaves it waiting behind the one in flight;
    /// answers the generation to start.
    fn begin(&mut self) -> Option<u64> {
        self.generation += 1;
        if self.in_flight {
            self.waiting = true;
            return None;
        }
        self.in_flight = true;
        Some(self.generation)
    }

    /// A read ended: whether its answer may land, and whether the waiting
    /// one has to start.
    fn end(&mut self, generation: u64) -> (bool, bool) {
        self.in_flight = false;
        let waiting = std::mem::take(&mut self.waiting);
        (!waiting && generation == self.generation, waiting)
    }

    /// A read that landed failed: answers whether another is due, at most
    /// [`READ_RETRIES`] in a row.
    fn failed(&mut self, now_unix_ms: u64) -> bool {
        if self.failures >= READ_RETRIES {
            self.failures = 0;
            self.retry_at_unix_ms = None;
            return false;
        }
        self.retry_at_unix_ms = Some(now_unix_ms + (READ_RETRY_FIRST_MS << self.failures));
        self.failures += 1;
        true
    }

    fn succeeded(&mut self) {
        self.failures = 0;
        self.retry_at_unix_ms = None;
    }
}

/// What one read of the opened Project found.
pub(super) struct OpenedMemoryLoad {
    project_id: String,
    /// `None` when the store has never held the Project.
    state: Option<hide_memory::ProjectMemoryState>,
    rows: Vec<MemoryRowSnapshot>,
    /// Each card's promotion, drawn on its row once the ledger names its
    /// agent under the lock.
    promotions: Vec<(u64, hide_memory::Promotion)>,
    /// Each listed card's current revision, which a dismissal holds for.
    revisions: HashMap<u64, u64>,
    suggestions: Vec<hide_memory::PromotionSuggestion>,
    expanded: Option<MemoryCardSnapshot>,
    search: Option<MemorySearchSnapshot>,
    archived: Vec<crate::model::MemoryArchivedSnapshot>,
}

impl Runtime {
    /// Checks a `hide memory` caller and takes what the command needs
    /// (B16, D-22): a caller on any linked machine is answered, its Project
    /// read by its own node (PRD
    /// core-host-node-move B14), an agent pane's own session is the one a
    /// `show` is recorded for, and only a pane no agent runs in is a person,
    /// whose `release` gives a card's report back.
    pub(crate) fn prepare_memory(
        &self,
        device: &str,
        caller: &str,
        expected: &crate::workspace_control::Context,
        command: crate::memory_command::MemoryCommand,
    ) -> Result<crate::memory_command::PreparedMemory, String> {
        let checkout = |(node, sessions_node): super::hosts::LinkedNode,
                        context: &crate::workspace_control::Context| {
            crate::memory_command::MemoryPlace {
                node,
                sessions_node,
                memory: crate::memory_command::PlaceMemory::Checkout(context.checkout_path.clone()),
            }
        };
        let (context, project, bot) = match crate::workspace_control::Caller::parse(caller) {
            // A Hide Bot seat reads its bot's own Memory and the Memory of
            // its bot's default project, the one its hooks are answered for
            // (ADR 0068), and changes no card: a card's change belongs to a
            // session in the project.
            crate::workspace_control::Caller::Desk { grant } => {
                crate::access::admit_seat(crate::access::memory_need(&command))?;
                self.desk_authority(device, grant)?;
                let (bot, memory) = self.desk_seat_bot(grant).ok_or("desk_not_running")?;
                let context = self.desk_seat_context(grant);
                let project = match &context {
                    Some(context) => Some(checkout(
                        self.memory_node(&context.device_id)
                            .map_err(str::to_owned)?,
                        context,
                    )),
                    None => None,
                };
                let bot = crate::memory_command::MemoryPlace {
                    node: self.node.clone(),
                    sessions_node: self.own_node(),
                    memory: crate::memory_command::PlaceMemory::Bot { bot, memory },
                };
                (context, project, Some(bot))
            }
            caller => {
                let linked = self.memory_node(device).map_err(str::to_owned)?;
                // The caller's checkout as it is now; Memory needs no window,
                // so the Views a Workspace query also checks do not matter.
                let context = self
                    .resolve_caller(device, caller)
                    .map_err(|refusal| refusal.reason.to_owned())?;
                if context != *expected {
                    return Err("caller_context_changed".into());
                }
                let project = checkout(linked, &context);
                (Some(context), Some(project), None)
            }
        };
        let caller_agents = match crate::workspace_control::Caller::parse(caller) {
            crate::workspace_control::Caller::Pane(pane) => self
                .delivery_state()
                .map(|ledger| {
                    ledger
                        .agents
                        .iter()
                        .filter(|record| {
                            !record.ended && record.pane == pane && record.machine == device
                        })
                        .map(|record| record.id.clone())
                        .collect()
                })
                .unwrap_or_default(),
            crate::workspace_control::Caller::Checkout { .. }
            | crate::workspace_control::Caller::Access { .. }
            | crate::workspace_control::Caller::Desk { .. }
            | crate::workspace_control::Caller::Background { .. } => Vec::new(),
        };
        // The pane's agent on the caller's own machine: a node's pane is
        // found among that node's agents, never this machine's. A pane is a
        // person's only while neither the engine nor the delivery ledger names an
        // agent in it, so an agent the engine has not listed yet is never one.
        let caller_kind = match crate::workspace_control::Caller::parse(caller) {
            crate::workspace_control::Caller::Pane(pane) => match self
                .machine_agents(device)
                .iter()
                .find(|agent| agent.pane_id == pane)
            {
                Some(agent) => crate::memory_command::MemoryCaller::Agent(
                    hide_session::Agent::from_kind(&agent.agent_kind).and_then(|provider| {
                        Some((provider.as_str().to_owned(), agent.session_id.clone()?))
                    }),
                ),
                None if !caller_agents.is_empty() => {
                    crate::memory_command::MemoryCaller::Agent(None)
                }
                None => crate::memory_command::MemoryCaller::Person,
            },
            crate::workspace_control::Caller::Checkout { .. }
            | crate::workspace_control::Caller::Access { .. }
            | crate::workspace_control::Caller::Desk { .. }
            | crate::workspace_control::Caller::Background { .. } => {
                crate::memory_command::MemoryCaller::Checkout
            }
        };
        let repository = context
            .as_ref()
            .and_then(|context| self.catalog_project_of(device, &context.checkout_path));
        // A device's catalog carries no branch list, and an empty one was
        // never read: neither can say a branch is missing.
        let branches = repository
            .map(|project| project.branches.clone())
            .filter(|branches| !branches.is_empty());
        let branch_checkouts = repository
            .map(|project| {
                project
                    .worktrees
                    .iter()
                    .filter(|worktree| !worktree.missing)
                    .filter_map(|worktree| Some((worktree.branch.clone()?, worktree.path.clone())))
                    .collect()
            })
            .unwrap_or_default();
        Ok(crate::memory_command::PreparedMemory {
            command,
            project,
            bot,
            ai_machines: self.ai_machines(),
            ai_usage: self.ai_usage(),
            database: self.memory_database_path(),
            caller: caller_kind,
            on: self.memory_on(),
            // An `add` has its caller waiting, so it is asked of the model
            // the rest of Hide AI uses, not Memory's light one.
            settings: self.ai_active().then(|| self.ai_settings.clone()).flatten(),
            language: self.output_language(),
            caller_agents,
            branches,
            branch_checkouts,
            context: self.worker_context.clone(),
        })
    }

    /// The repository of the worktree catalog that holds `path` on `device`,
    /// as its root or one of its worktrees.
    pub(super) fn catalog_project_of(
        &self,
        device: &str,
        path: &str,
    ) -> Option<&crate::model::ProjectWorktreesSnapshot> {
        let holds = |project: &&crate::model::ProjectWorktreesSnapshot| {
            project.root_path == path
                || project
                    .worktrees
                    .iter()
                    .any(|worktree| worktree.path == path)
        };
        if device == self.node.as_str() {
            self.worktree_catalog.projects.iter().find(holds)
        } else {
            self.device_worktrees
                .get(device)?
                .projects
                .values()
                .find(holds)
        }
    }

    /// The opened Project's folder, with the machine that holds it.
    pub(super) fn project_memory_path(&self) -> Option<&(crate::node::NodeId, String)> {
        self.project_memory.path.as_ref()
    }

    /// Memory's id for the Project a shell opened, once a read resolved it.
    pub(super) fn named_memory_project(&self) -> Option<&str> {
        self.snapshot
            .memory
            .as_ref()
            .and_then(|memory| memory.project.as_ref())?;
        self.project_memory.project_id.as_deref()
    }

    fn memory_section(&mut self) -> &mut MemorySnapshot {
        self.snapshot
            .memory
            .get_or_insert_with(MemorySnapshot::default)
    }

    /// One navigation intent, scoped before any focus or Tools state moves.
    pub(super) fn navigate_project_memory(
        &mut self,
        payload: events::ProjectMemoryNavigatePayload,
    ) -> bool {
        let (changed, read) =
            self.change_look(|runtime| runtime.navigate_project_memory_steps(payload));
        changed || read
    }

    /// The steps of `navigate_project_memory`, which runs them as one selection (`look.rs`).
    fn navigate_project_memory_steps(
        &mut self,
        payload: events::ProjectMemoryNavigatePayload,
    ) -> bool {
        let usable = self.catalog_workspaces().any(|workspace| {
            workspace.id == payload.workspace_id
                && workspace.device_id == payload.device_id
                && workspace
                    .checkouts
                    .iter()
                    .any(|checkout| checkout.id == payload.checkout_id && checkout.exists)
        });
        if !usable {
            self.set_error(
                "memory.project_unavailable",
                "This project's checkout is unavailable",
                true,
            );
            return true;
        }
        let Some(key) = self
            .workspace_key(&payload.workspace_id, &payload.checkout_id)
            .filter(|key| key.0 == payload.device_id)
        else {
            self.set_error(
                "memory.project_unavailable",
                "This project's checkout is unavailable",
                true,
            );
            return true;
        };
        if payload.request_id.is_empty()
            || payload.request_id.len() > 128
            || !self.separate_view_areas()
        {
            self.set_error(
                "memory.navigation_unavailable",
                "Memory navigation is unavailable",
                true,
            );
            return true;
        }
        if payload.device_id == self.node.as_str() {
            self.focus_checkout(&payload.workspace_id, &payload.checkout_id);
            if self.snapshot.navigator.focused_checkout_id.as_deref()
                == Some(payload.checkout_id.as_str())
            {
                self.supersede_memory_navigation();
                self.bring_device_forward(payload.device_id);
                self.show_project_memory_at(&key, payload.workspace_id);
                self.sync_workspace_view();
            }
        } else {
            let device = payload.device_id;
            let request = payload.request_id;
            let project = payload.workspace_id;
            self.request_remote_control(events::RemoteControlPayload {
                target_id: device.clone(),
                request_id: request.clone(),
                focus_device: false,
                report_pane_focus_outcome: false,
                request: events::RemoteControlRequest::FocusWorkspace {
                    workspace_id: project.clone(),
                    checkout_id: Some(payload.checkout_id),
                },
            });
            self.attach_memory_navigation(&device, &request, project);
            self.sync_workspace_view();
        }
        true
    }

    /// Opens a catalog Project's Memory for a screen, or reads it again; no
    /// `workspace_id` closes it (`memory_open`). Opening another Project
    /// leaves nothing of the previous one, and its reads can no longer land.
    pub(super) fn open_project_memory(&mut self, workspace_id: Option<String>) -> bool {
        let Some(workspace_id) = workspace_id else {
            let open = self
                .snapshot
                .memory
                .as_ref()
                .is_some_and(|memory| memory.project.is_some());
            if open {
                self.project_memory = ProjectMemoryWork {
                    action: self.project_memory.action.take(),
                    head_off: self.project_memory.head_off.take(),
                    failure: self.project_memory.failure.take(),
                    enable_after_hook_update: self.project_memory.enable_after_hook_update.take(),
                    enable_after_hook_read: self.project_memory.enable_after_hook_read.take(),
                    // The tracker follows every Project's promotions and may
                    // be mid-check; closing a read must not drop its flight.
                    promotions: std::mem::take(&mut self.project_memory.promotions),
                    presses: std::mem::take(&mut self.project_memory.presses),
                    ..ProjectMemoryWork::default()
                };
                self.project_memory.reads.generation += 1;
                self.memory_section().project = None;
            }
            return open;
        };
        let same = self
            .snapshot
            .memory
            .as_ref()
            .and_then(|memory| memory.project.as_ref())
            .is_some_and(|project| project.workspace_id == workspace_id);
        if !same {
            self.project_memory.reads.succeeded();
            self.project_memory.project_id = None;
            self.project_memory.row_on = false;
            self.project_memory.expanded = None;
            self.project_memory.search = None;
            self.memory_section().project = Some(ProjectMemorySnapshot {
                workspace_id: workspace_id.clone(),
                loading: true,
                ..ProjectMemorySnapshot::default()
            });
        }
        match self.memory_folder(&workspace_id) {
            Err(unavailable) => {
                self.project_memory.path = None;
                self.project_memory.reads.generation += 1;
                if let Some(project) = self.memory_section().project.as_mut() {
                    *project = ProjectMemorySnapshot {
                        workspace_id,
                        unavailable: Some(unavailable),
                        ..ProjectMemorySnapshot::default()
                    };
                }
            }
            Ok(path) => {
                self.settle_opened_memory(&path);
                self.project_memory.path = Some(path);
                self.refresh_project_memory();
            }
        }
        true
    }

    /// Where a catalog Project's Memory is read from, with the machine that
    /// reads its files. Every registered device keeps its Projects' Memory
    /// in the core's store; reading waits for its link and reader.
    pub(super) fn memory_folder(
        &self,
        workspace_id: &str,
    ) -> Result<(crate::node::NodeId, String), MemoryUnavailableSnapshot> {
        let workspace = self
            .catalog_workspaces()
            .find(|workspace| workspace.id == workspace_id)
            .ok_or(MemoryUnavailableSnapshot::Unregistered)?;
        let node = self
            .memory_folder_node(&workspace.device_id)
            .ok_or(MemoryUnavailableSnapshot::Unregistered)?;
        Ok((node, workspace.path.clone()))
    }

    /// The machine a catalog Project's folder is on, its link down or not.
    pub(super) fn memory_folder_node(&self, device_id: &str) -> Option<crate::node::NodeId> {
        match self.linked_node(device_id) {
            Ok((node, _)) => Some(node),
            Err("link_down") => crate::node::NodeId::parse(device_id).ok(),
            Err(_) => None,
        }
    }

    /// Shows one card of the opened Project in full, or none.
    pub(super) fn expand_memory_card(&mut self, workspace_id: &str, number: Option<u64>) -> bool {
        if !self.memory_opened(workspace_id) {
            return false;
        }
        // A card opened from elsewhere (a conversation's card line, B33) that
        // the standing search does not show for certain clears the search, so
        // it is shown: the search's answer may not have landed yet.
        let shown = |project: &crate::model::ProjectMemorySnapshot, query: &str, number: u64| {
            project
                .search
                .as_ref()
                .is_some_and(|search| search.query == query && search.numbers.contains(&number))
        };
        let mut cleared = false;
        if let Some(number) = number
            && let Some(query) = self.project_memory.search.clone()
            && !self
                .memory_section()
                .project
                .as_ref()
                .is_some_and(|project| shown(project, &query, number))
        {
            self.project_memory.search = None;
            if let Some(project) = self.memory_section().project.as_mut() {
                project.search = None;
            }
            cleared = true;
        }
        if self.project_memory.expanded == number && !cleared {
            return false;
        }
        self.project_memory.expanded = number;
        if number.is_none()
            && let Some(project) = self.memory_section().project.as_mut()
        {
            project.expanded = None;
        }
        self.refresh_project_memory();
        true
    }

    /// Runs the matcher over the opened Project; empty words clear it.
    pub(super) fn search_project_memory(&mut self, workspace_id: &str, query: String) -> bool {
        if !self.memory_opened(workspace_id) {
            return false;
        }
        if query.len() > SEARCH_LIMIT_BYTES {
            self.set_error("memory.search_too_long", "Search with fewer words", false);
            return true;
        }
        let query = Some(query.trim().to_owned()).filter(|query| !query.is_empty());
        if self.project_memory.search == query {
            return false;
        }
        self.project_memory.search = query;
        if self.project_memory.search.is_none()
            && let Some(project) = self.memory_section().project.as_mut()
        {
            project.search = None;
        }
        self.refresh_project_memory();
        true
    }

    /// The Memory tab said how many older cards were cleared to make room,
    /// the newest at `through_unix_ms`: they are seen, so the tab opened
    /// again says nothing until another is cleared. Written off the lock.
    pub(super) fn memory_evictions_seen(
        &mut self,
        workspace_id: &str,
        through_unix_ms: u64,
    ) -> bool {
        if !self.memory_opened(workspace_id) {
            return false;
        }
        let (Some(project_id), Some(context)) = (
            self.project_memory.project_id.clone(),
            self.worker_context.clone(),
        ) else {
            return false;
        };
        let database = self.memory_database_path();
        let spawn = thread::Builder::new()
            .name("hide-project-memory-seen".to_owned())
            .spawn(move || {
                let marked = super::memory::open_memory_store(&database)
                    .and_then(|store| store.mark_evictions_seen(&project_id, through_unix_ms));
                if let Err(error) = marked {
                    crate::diagnostic!(json!({
                        "component": "memory",
                        "kind": "memory.evictions_seen_failed",
                        "project_id": project_id,
                        "message": error.to_string(),
                    }));
                    return;
                }
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                lock(&runtime).refresh_project_memory();
            });
        if let Err(error) = spawn {
            self.push_diagnostic(
                "memory.evictions_seen_not_started",
                format!("Project Memory could not record the cleared cards as seen: {error}"),
            );
        }
        false
    }

    fn memory_opened(&self, workspace_id: &str) -> bool {
        self.snapshot
            .memory
            .as_ref()
            .and_then(|memory| memory.project.as_ref())
            .is_some_and(|project| project.workspace_id == workspace_id)
    }

    /// Reads the opened Project's Memory again once a failed read's wait
    /// ran out, on the coordinator's tick.
    pub(super) fn tick_project_memory_read(&mut self, now_unix_ms: u64) {
        if self
            .project_memory
            .reads
            .retry_at_unix_ms
            .is_some_and(|at| now_unix_ms >= at)
        {
            self.project_memory.reads.retry_at_unix_ms = None;
            self.refresh_project_memory();
        }
    }

    /// Reads the opened Project's Memory again, after a change to it or to
    /// what the screen asks of it.
    pub(super) fn refresh_project_memory(&mut self) {
        let Some((node, path)) = self.project_memory.path.clone() else {
            return;
        };
        let Some(context) = self.worker_context.clone() else {
            return;
        };
        let sessions_node = match self.memory_node(node.as_str()) {
            Ok((_, link)) => link,
            Err(reason) => {
                crate::diagnostic!(json!({
                    "component": "memory",
                    "kind": "memory.read_unreachable",
                    "device": node.as_str(),
                    "reason": reason,
                }));
                if let Some(project) = self.memory_section().project.as_mut() {
                    project.loading = false;
                    project.unavailable = Some(MemoryUnavailableSnapshot::Unreadable);
                }
                return;
            }
        };
        let Some(generation) = self.project_memory.reads.begin() else {
            return;
        };
        let database = self.memory_database_path();
        let expanded = self.project_memory.expanded;
        let search = self.project_memory.search.clone();
        let spawn = thread::Builder::new()
            .name("hide-project-memory-read".to_owned())
            .spawn(move || {
                let result = load_opened_memory(
                    &node,
                    sessions_node.as_ref(),
                    &database,
                    &path,
                    expanded,
                    search,
                );
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                let changed = lock(&runtime).ingest_project_memory(generation, result);
                drop(runtime);
                if changed {
                    context.notifier.notify();
                }
            });
        if let Err(error) = spawn {
            self.project_memory.reads.in_flight = false;
            self.push_diagnostic(
                "memory.read_not_started",
                format!("Project Memory reader could not start: {error}"),
            );
        }
    }

    fn ingest_project_memory(
        &mut self,
        generation: u64,
        result: Result<OpenedMemoryLoad, String>,
    ) -> bool {
        let (lands, waiting) = self.project_memory.reads.end(generation);
        if waiting {
            self.refresh_project_memory();
        }
        if !lands {
            return false;
        }
        self.project_memory.presses.shown(generation);
        let load = match result {
            Ok(load) => {
                self.project_memory.reads.succeeded();
                load
            }
            Err(message) => {
                let retry = self.project_memory.reads.failed(super::memory::now_ms());
                crate::diagnostic!(json!({
                    "component": "memory",
                    "kind": "memory.read_failed",
                    "message": message,
                    "failures": self.project_memory.reads.failures,
                    "retry": retry,
                }));
                // The list stays as the last read left it while the read is
                // tried again; only a read that keeps failing is unreadable.
                if retry {
                    return false;
                }
                if let Some(project) = self.memory_section().project.as_mut() {
                    project.loading = false;
                    project.unavailable = Some(MemoryUnavailableSnapshot::Unreadable);
                }
                return true;
            }
        };
        self.project_memory.project_id = Some(load.project_id);
        let row_on = load.state.as_ref().is_some_and(|state| state.enabled);
        self.project_memory.row_on = row_on;
        // Off for every project, no project's Memory is on, whatever its own
        // switch keeps; every screen draws this one answer.
        let on_for_all = self.memory_on();
        let Some(project) = self.memory_section().project.as_mut() else {
            return false;
        };
        project.loading = false;
        project.unavailable = None;
        project.enabled = row_on && on_for_all;
        project.consent_required = load
            .state
            .as_ref()
            .is_some_and(|state| state.consent_required);
        project.capacity_reached = load
            .state
            .as_ref()
            .is_some_and(|state| state.capacity_reached);
        project.evicted_cards = load.state.as_ref().map_or(0, |state| state.evicted_count);
        project.evicted_through_unix_ms = load
            .state
            .as_ref()
            .and_then(|state| state.evicted_through_unix_ms);
        let project_id = self.project_memory.project_id.clone().unwrap_or_default();
        let mut rows = load.rows;
        let mut questions = Vec::new();
        let closed = load
            .promotions
            .iter()
            .filter_map(|(number, promotion)| {
                (promotion.state == hide_memory::PromotionState::ClosedUnmerged).then_some(*number)
            })
            .collect::<std::collections::HashSet<_>>();
        let mut open = false;
        // An unbuilt card the operator kept at its current text is not asked
        // about again, its document disagreement included, until its text
        // changes.
        let mut left = std::collections::HashSet::new();
        for (number, promotion) in &load.promotions {
            open |= matches!(
                promotion.state,
                hide_memory::PromotionState::Running
                    | hide_memory::PromotionState::PrOpen
                    | hide_memory::PromotionState::Building
                    | hide_memory::PromotionState::Ready
            );
            let snapshot = self.promotion_snapshot(&project_id, *number, promotion);
            let Some(row) = rows.iter_mut().find(|row| row.number == *number) else {
                continue;
            };
            match promotion.state {
                hide_memory::PromotionState::Failed => {
                    questions.push(MemoryQuestionSnapshot::Failed {
                        number: *number,
                        title: row.title.clone(),
                        start_failure: promotion
                            .failure
                            .as_deref()
                            .map(crate::model::MemoryStartFailure::of),
                    });
                }
                hide_memory::PromotionState::Unbuilt => {
                    questions.push(MemoryQuestionSnapshot::Unbuilt {
                        number: *number,
                        title: row.title.clone(),
                        reason: promotion
                            .failure
                            .as_deref()
                            .map(str::trim)
                            .filter(|reason| !reason.is_empty())
                            .map(|reason| {
                                reason
                                    .chars()
                                    .take(crate::model::MemoryStartFailure::DETAIL_CHARS)
                                    .collect()
                            }),
                    });
                }
                hide_memory::PromotionState::Kept
                    if load.revisions.get(number) == Some(&promotion.revision) =>
                {
                    left.insert(*number);
                }
                _ => {}
            }
            row.promotion = snapshot;
        }
        questions.extend(rows.iter().filter_map(|row| {
            let document = row.document_comparison.as_ref()?;
            if matches!(row.kind, MemoryCardKind::Fact | MemoryCardKind::Preference)
                || document.authority == hide_memory::DocumentAuthority::Outdated
                || closed.contains(&row.number)
                || left.contains(&row.number)
                || row.promotion.as_ref().is_some_and(|promotion| {
                    matches!(
                        promotion.state,
                        crate::model::MemoryPromotionState::Running
                            | crate::model::MemoryPromotionState::PrOpen
                            | crate::model::MemoryPromotionState::Ready
                            | crate::model::MemoryPromotionState::Failed
                            | crate::model::MemoryPromotionState::Unconfirmed
                            | crate::model::MemoryPromotionState::Building
                            | crate::model::MemoryPromotionState::Unbuilt
                    )
                })
            {
                return None;
            }
            Some(MemoryQuestionSnapshot::DocsDisagree {
                number: row.number,
                title: row.title.clone(),
                document: document.clone(),
            })
        }));
        questions.extend(load.suggestions.iter().filter_map(|suggestion| {
            let row = rows.iter().find(|row| row.number == suggestion.number)?;
            Some(MemoryQuestionSnapshot::Promote {
                number: suggestion.number,
                title: row.title.clone(),
                human_session_count: suggestion.human_session_count,
                pulled_session_count: suggestion.pulled_session_count,
            })
        }));
        if open {
            self.project_memory.promotions.mark_open();
        }
        let Some(project) = self.memory_section().project.as_mut() else {
            return false;
        };
        project.usable_cards = if project.enabled {
            rows.iter()
                .filter(|row| {
                    !row.verifying
                        && row.document_comparison.as_ref().is_none_or(|comparison| {
                            comparison.authority == hide_memory::DocumentAuthority::CardNewer
                        })
                        && !row.promotion.as_ref().is_some_and(|promotion| {
                            promotion.state == crate::model::MemoryPromotionState::Merged
                        })
                })
                .count()
        } else {
            0
        };
        if *project.rows != rows {
            project.rows = Arc::new(rows);
        }
        project.questions = questions;
        project.expanded = load.expanded;
        project.search = load.search;
        project.archived = load.archived;
        self.sync_project_memory();
        self.finish_remade_batches();
        true
    }

    /// Copies the opened Project's analysis state, forgotten card and running
    /// action onto its snapshot.
    pub(super) fn sync_project_memory(&mut self) {
        let work = self
            .project_memory
            .project_id
            .as_deref()
            .and_then(|id| self.memory_work.projects.get(id))
            .cloned()
            .unwrap_or_default();
        let action = self
            .project_memory
            .action
            .as_ref()
            .filter(|(workspace_id, _)| self.memory_opened(workspace_id))
            .map(|(_, action)| *action)
            .or_else(|| {
                self.project_memory
                    .enable_after_hook_read
                    .as_deref()
                    .is_some_and(|workspace_id| self.memory_opened(workspace_id))
                    .then_some(MemoryAction::Enable)
            });
        let preparing = self
            .project_memory
            .enable_after_hook_update
            .as_deref()
            .is_some_and(|id| self.memory_opened(id));
        let failure = self
            .project_memory
            .failure
            .as_ref()
            .filter(|(id, _)| self.memory_opened(id))
            .map(|(_, action)| *action);
        let ai_ready = self.ai_active() && self.ai_settings.is_some() && !self.usage_paused();
        let Some(project) = self
            .snapshot
            .memory
            .as_mut()
            .and_then(|memory| memory.project.as_mut())
        else {
            return;
        };
        // Hide AI that is off is "not ready" at once, not after a pass
        // fails (D-27); while Memory is off nothing is analyzed.
        project.analysis = match (project.enabled, ai_ready) {
            (false, _) => MemoryAnalysisState::Idle,
            (true, false) => MemoryAnalysisState::AiNotReady,
            (true, true) => work.analysis,
        };
        project.checking_card = if project.analysis == MemoryAnalysisState::Checking {
            work.checking_card
        } else {
            None
        };
        project.check_resume_at_unix_ms =
            if project.analysis == MemoryAnalysisState::CheckBudgetExhausted {
                work.check_resume_at_unix_ms
            } else {
                None
            };
        project.forgotten = work.forgotten;
        project.pending_action = action.or(preparing.then_some(MemoryAction::Enable));
        project.preparing_hooks = preparing;
        project.action_failure = failure;
    }

    /// Being told of Memory for every project brings the agent hooks that
    /// carry it up to date, as turning one Project on does; hooks not read
    /// yet are the kit's own to keep.
    pub(super) fn bring_memory_hooks_up_to_date(&mut self) {
        if self.hook_diagnosis.is_none() || self.hooks_support_memory() {
            return;
        }
        let parts = self.local_hook_parts_to_repair();
        if !parts.is_empty() {
            let node = self.node.clone();
            self.queue_kit_reinstall(node.as_str(), parts);
        }
    }

    pub(super) fn hooks_support_memory(&self) -> bool {
        self.hook_diagnosis.as_ref().is_some_and(|diagnosis| {
            diagnosis.runtimes.iter().any(|row| {
                row.memory_compatibility.supports_injection()
                    && matches!(row.status, HookStatus::Installed { version } if version >= hide_agent_hooks::HOOK_ENTRY_VERSION)
            })
        })
    }

    /// One operator action on a catalog Project's Memory (B19, B22, B24),
    /// from its Memory tab. One action runs at a time; another is refused
    /// with the reason.
    pub(super) fn apply_memory_action(&mut self, payload: events::MemoryActionPayload) -> bool {
        let workspace = payload.workspace_id.clone();
        let action = payload.action;
        if let Err(refusal) = self.begin_memory_action(payload) {
            self.memory_action_failed(
                &workspace,
                action,
                refusal.kind,
                refusal.message,
                refusal.retryable,
            );
        }
        true
    }

    /// Starts `payload`'s action on the write thread, or answers why it
    /// cannot start; a 제안 row's press draws that answer on its row.
    pub(super) fn begin_memory_action(
        &mut self,
        payload: events::MemoryActionPayload,
    ) -> Result<(), MemoryRefusal> {
        let (node, path) = match self.memory_folder(&payload.workspace_id) {
            Ok(folder) => folder,
            Err(_) => {
                return Err(MemoryRefusal::new(
                    "memory.project_unavailable",
                    "This Project is no longer registered",
                    false,
                ));
            }
        };
        let sessions_node = match self.memory_node(node.as_str()) {
            Ok((_, link)) => link,
            Err(reason) => {
                crate::diagnostic!(json!({
                    "component": "memory", "kind": "memory.action_unreachable",
                    "workspace_id": payload.workspace_id, "device": node.as_str(), "reason": reason,
                }));
                return Err(MemoryRefusal::new(
                    "memory.project_unreachable",
                    crate::memory_command::next_action(reason),
                    true,
                ));
            }
        };
        if self.project_memory.enable_after_hook_update.is_some() {
            return Err(MemoryRefusal::new(
                "memory.action_busy",
                "Wait for the pending Memory change to finish",
                false,
            ));
        }
        if let Some((_, running)) = &self.project_memory.action {
            return Err(MemoryRefusal::new(
                "memory.action_busy",
                format!(
                    "Wait for the Memory change \"{}\" to finish",
                    running.as_str()
                ),
                false,
            ));
        }
        if payload.action == MemoryAction::Enable && !self.hooks_support_memory() {
            // Turning Memory on is the operator's word to bring the agent
            // hooks that carry it up to date: the kit's Reinstall of this
            // Mac's hook parts, which owns every hook write (PRD device-parity
            // D-27). Memory turns on once they land.
            // The hooks are read once the core starts; a press before that
            // waits for the read rather than asking for another.
            if self.hook_diagnosis.is_none() {
                if self
                    .project_memory
                    .enable_after_hook_read
                    .as_ref()
                    .is_some_and(|held| *held != payload.workspace_id)
                {
                    return Err(MemoryRefusal::new(
                        "memory.action_busy",
                        "Wait for Memory to turn on in the other Project",
                        false,
                    ));
                }
                self.project_memory.failure = None;
                self.project_memory.enable_after_hook_read = Some(payload.workspace_id);
                self.sync_project_memory();
                return Ok(());
            }
            let parts = self.local_hook_parts_to_repair();
            if !parts.is_empty() {
                let node = self.node.clone();
                self.queue_kit_reinstall(node.as_str(), parts);
                self.project_memory.failure = None;
                self.project_memory.enable_after_hook_update = Some(payload.workspace_id);
                self.sync_project_memory();
                return Ok(());
            }
            // No agent here takes Memory's hooks; Memory is on for the ones
            // installed later, which the kit sets up with Memory.
        }
        let Some(context) = self.worker_context.clone() else {
            return Err(MemoryRefusal::new(
                "memory.worker_unavailable",
                "The Project Memory writer is unavailable",
                true,
            ));
        };
        // A recheck is finished by Hide AI's check, so it is refused while
        // Hide AI is off, as `hide memory recheck` is (PRD
        // memory-self-improve D-41).
        if payload.action == MemoryAction::Recheck && !self.ai_active() {
            return Err(MemoryRefusal::new(
                "memory.recheck_ai_off",
                "Rechecking needs Hide AI; turn it on in Settings > Hide AI",
                false,
            ));
        }
        // The Project's id is only known once the worker read the folder; a
        // pass is stopped now and again when the switch is written.
        if matches!(payload.action, MemoryAction::Disable | MemoryAction::Delete) {
            self.cancel_memory_pass();
        }
        // A batch commits on a local branch: a folder that is not a git
        // repository takes none (PRD hide-ai-branch-first-apply D-09). The
        // tab holds the button; a screen behind it is refused here. How many
        // branches already wait never holds one (operator decision
        // 2026-10-31, replacing D-17).
        if payload.action == MemoryAction::Promote && !self.is_git_project(&node, &path) {
            let kind = "memory.not_git";
            crate::diagnostic!(json!({
                "component": "memory", "kind": "promotion.refused",
                "workspace_id": payload.workspace_id, "reason": kind,
            }));
            return Err(MemoryRefusal::new(
                kind,
                "Documents are fixed on a git branch; this folder is not a git repository",
                false,
            ));
        }
        let start = match payload.action {
            MemoryAction::Promote => match self.promotion_start(&node, &path) {
                Ok(start) => Some(start),
                Err(reason) => {
                    crate::diagnostic!(json!({
                        "component": "memory",
                        "kind": "promotion.start_unavailable",
                        "workspace_id": payload.workspace_id,
                        "reason": reason,
                    }));
                    return Err(MemoryRefusal::new(
                        "memory.promotion_unavailable",
                        "Hide cannot start an agent for this Project right now",
                        true,
                    ));
                }
            },
            _ => None,
        };
        let action = payload.action;
        let number = payload.number;
        self.project_memory.failure = None;
        self.project_memory.action = Some((payload.workspace_id.clone(), action));
        self.sync_project_memory();
        let database = self.memory_database_path();
        let spawn = thread::Builder::new()
            .name("hide-project-memory-write".to_owned())
            .spawn(move || {
                // A promotion's cards are written as running before its agent
                // is started, which can take tens of seconds: the read that
                // shows them is asked for as soon as they are.
                let reserved = || {
                    if let Some(runtime) = context.runtime.upgrade() {
                        let mut guard = lock(&runtime);
                        guard.refresh_project_memory();
                    }
                };
                let result = mutate_memory(
                    &node,
                    sessions_node.as_ref(),
                    &database,
                    &path,
                    &payload,
                    start,
                    &reserved,
                );
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                let changed = lock(&runtime).finish_memory_action(action, number, result);
                drop(runtime);
                if changed {
                    context.notifier.notify();
                }
            });
        if let Err(error) = spawn {
            self.project_memory.action = None;
            self.sync_project_memory();
            return Err(MemoryRefusal::new(
                "memory.worker_failed",
                format!("The Project Memory writer could not start: {error}"),
                true,
            ));
        }
        Ok(())
    }

    /// Turns a Project's Memory off with the whole of its Hide AI, whatever
    /// the screen knew of it. One that cannot be turned off now (another
    /// change runs, its machine is away) is turned off by the next pass,
    /// which is asked for at once and reads nothing of it.
    pub(super) fn turn_memory_off_with_hide_ai(&mut self, workspace_id: String) -> bool {
        // The pass it may be read by stops even when the switch cannot be written.
        self.cancel_memory_pass();
        let begun = self.begin_memory_action(events::MemoryActionPayload {
            numbers: Vec::new(),
            workspace_id: workspace_id.clone(),
            action: MemoryAction::Disable,
            number: None,
            change: None,
        });
        match begun {
            Ok(()) => {
                self.project_memory.head_off = Some(workspace_id);
                true
            }
            Err(refusal) => {
                self.wake_memory_pass();
                crate::diagnostic!(json!({
                    "component": "memory", "kind": "hide_ai_off.switch_kept",
                    "workspace_id": workspace_id, "reason": refusal.kind,
                }));
                false
            }
        }
    }

    pub(super) fn memory_action_failed(
        &mut self,
        workspace: &str,
        action: MemoryAction,
        kind: &str,
        message: impl Into<String>,
        retryable: bool,
    ) {
        self.project_memory.failure = Some((workspace.to_owned(), action));
        self.set_error(kind, message, retryable);
        self.sync_project_memory();
    }

    fn finish_memory_action(
        &mut self,
        action: MemoryAction,
        number: Option<u64>,
        result: Result<MemoryActionOutcome, String>,
    ) -> bool {
        let workspace = self
            .project_memory
            .action
            .take()
            .map(|(workspace, _)| workspace);
        // A dismissal the store wrote ends the card's way into the documents
        // (B29): the opened list drops that question now, so its 제안 row does
        // not wait for the read below, which a busy store can delay or refuse.
        // What the card says against a document is the Memory tab's and stays.
        if let (Ok(_), MemoryAction::Dismiss, Some(dismissed), Some(workspace)) =
            (&result, action, number, workspace.as_deref())
            && self.memory_opened(workspace)
            && let Some(project) = self.memory_section().project.as_mut()
        {
            project.questions.retain(|question| match question {
                MemoryQuestionSnapshot::Promote { number, .. }
                | MemoryQuestionSnapshot::Failed { number, .. }
                | MemoryQuestionSnapshot::Unbuilt { number, .. } => *number != dismissed,
                MemoryQuestionSnapshot::DocsDisagree { .. } => true,
            });
        }
        let refused = result.as_ref().err().cloned();
        let head_off = self
            .project_memory
            .head_off
            .take_if(|_| action == MemoryAction::Disable);
        match result {
            Ok(outcome) => {
                if let Some((kind, message)) = outcome.diagnostic {
                    self.push_diagnostic(kind, message);
                }
                let project_id = outcome.project_id;
                if let Some(head_off) = head_off {
                    self.memory_turned_off_with_hide_ai(head_off, outcome.was);
                }
                match (action, number) {
                    (MemoryAction::Enable, _) => self.wake_project_memory(&project_id),
                    // A pass that started between the request and the store
                    // write still saw the Project on; the store refuses its
                    // cards, and this stops it asking the provider.
                    (MemoryAction::Disable | MemoryAction::Delete, _) => {
                        self.quiet_project_memory(&project_id)
                    }
                    (MemoryAction::Forget, Some(number)) => {
                        self.note_memory_change(&project_id, MemoryChange::Forgot(number))
                    }
                    (MemoryAction::Undo, Some(number)) => {
                        self.note_memory_change(&project_id, MemoryChange::Undid(number))
                    }
                    (MemoryAction::Promote, _) => {
                        if let Some((number, attempt, start)) = outcome.unseen {
                            self.project_memory
                                .promotions
                                .add_unseen((project_id.clone(), number, attempt), start);
                        }
                        self.promotions_moved()
                    }
                    _ => {}
                }
            }
            Err(message) => {
                if let Some(workspace) = &workspace {
                    self.memory_action_failed(
                        workspace,
                        action,
                        "memory.action_failed",
                        message,
                        true,
                    );
                }
            }
        }
        self.sync_project_memory();
        self.refresh_project_memory();
        if let (Some(workspace), Some(number)) = (workspace.as_deref(), number) {
            let shown_by = self.project_memory.reads.generation;
            let refused = refused.map(|reason| {
                super::suggestion_memory::Refusal::of("memory.action_failed", reason)
            });
            self.settle_row_press(workspace, number, refused.map_or(Ok(shown_by), Err));
        }
        self.run_row_presses();
        true
    }

    pub(super) fn settle_memory_hook_preparation(&mut self) {
        if self.project_memory.enable_after_hook_update.is_none() {
            return;
        }
        let kit = self.kit_state(self.node.as_str());
        let failed = !kit.busy
            && (kit.unavailable.is_some()
                || kit.refused.is_some()
                || kit.components.iter().any(|part| {
                    part.id.is_hook() && part.state == hide_kit::ComponentState::Failed
                }));
        if failed && let Some(workspace) = self.project_memory.enable_after_hook_update.take() {
            self.memory_action_failed(
                &workspace,
                MemoryAction::Enable,
                "memory.hook_preparation_failed",
                "Agent hook preparation failed; repair the kit or retry Memory",
                true,
            );
        }
    }

    /// The hooks could not be read: a switch press held for that read is
    /// refused, so the switch the operator pressed does not stay pending.
    pub(crate) fn hook_diagnosis_failed(&mut self) -> bool {
        let Some(workspace) = self.project_memory.enable_after_hook_read.take() else {
            return false;
        };
        self.memory_action_failed(
            &workspace,
            MemoryAction::Enable,
            "memory.hooks_unread",
            "Hide could not read the agent hooks; turn Memory on again",
            false,
        );
        true
    }

    /// Turns Memory on for the Project whose switch started a hook update,
    /// once the hooks carry Memory; a press held for the first hook read
    /// runs now as if it had just been pressed.
    pub(super) fn enable_memory_after_hook_update(&mut self) {
        if let Some(workspace_id) = self.project_memory.enable_after_hook_read.take() {
            self.apply_memory_action(events::MemoryActionPayload {
                workspace_id,
                action: MemoryAction::Enable,
                number: None,
                numbers: Vec::new(),
                change: None,
            });
            return;
        }
        if !self.hooks_support_memory() {
            return;
        }
        let Some(workspace_id) = self.project_memory.enable_after_hook_update.take() else {
            return;
        };
        self.apply_memory_action(events::MemoryActionPayload {
            workspace_id,
            action: MemoryAction::Enable,
            number: None,
            numbers: Vec::new(),
            change: None,
        });
    }
}

/// Why a Memory action did not start: the error's kind and message, and
/// whether asking again may succeed.
pub(super) struct MemoryRefusal {
    pub(super) kind: &'static str,
    pub(super) message: String,
    pub(super) retryable: bool,
}

impl MemoryRefusal {
    fn new(kind: &'static str, message: impl Into<String>, retryable: bool) -> Self {
        Self {
            kind,
            message: message.into(),
            retryable,
        }
    }
}

struct MemoryActionOutcome {
    project_id: String,
    /// What the switch said before it was turned off, none for a Project the
    /// store never held.
    was: Option<bool>,
    diagnostic: Option<(String, String)>,
    /// A promotion whose agent was started but not seen yet: the card, the
    /// attempt and its start, for the tracker to ask again.
    unseen: Option<(u64, u32, super::memory_promotion::PromotionStart)>,
}

/// Turns the Memory of a Hide Bot bot's folder on or off, or deletes it
/// (PRD Hide Bot 2 D-17), by the project it was turned on as and never by
/// its path again, so the project checked is the project changed (review
/// round 1); the same change a Project's switch makes, on being the
/// disclosure accepted. Off the lock. Off and delete of a store never made
/// make none.
pub(super) fn switch_bot_memory(
    node: &crate::node::NodeId,
    database: &Path,
    memory: &crate::desk::bots::BotMemory,
    action: MemoryAction,
) -> Result<(), String> {
    if action != MemoryAction::Enable && !hide_memory::MemoryStore::exists(database) {
        return Ok(());
    }
    let root = hide_platform::path::from_wire(&memory.root).map_err(|error| error.to_string())?;
    let mut store =
        super::memory::open_memory_store(database).map_err(|error| error.to_string())?;
    if let Some((kind, message)) = switch_project(&mut store, &memory.id, &root, node, action)? {
        crate::diagnostic!(json!({"component": "memory", "kind": kind, "message": message}));
    }
    Ok(())
}

/// A Project's Memory turned on (the disclosure accepted), off, or deleted
/// with its data; what a deletion left for later, said for the log.
fn switch_project(
    store: &mut hide_memory::MemoryStore,
    id: &str,
    root: &Path,
    node: &crate::node::NodeId,
    action: MemoryAction,
) -> Result<Option<(String, String)>, String> {
    match action {
        MemoryAction::Enable => {
            store
                .ensure_project(id, root, node.as_str())
                .map_err(|error| error.to_string())?;
            store
                .set_enabled(id, true, true)
                .map_err(|error| error.to_string())?;
            Ok(None)
        }
        // A Project the store never held has no Memory to turn off.
        MemoryAction::Disable => match store.set_enabled(id, false, false) {
            Ok(()) | Err(hide_memory::MemoryError::ProjectMissing) => Ok(None),
            Err(error) => Err(error.to_string()),
        },
        MemoryAction::Delete => {
            let deletion = store
                .delete_project_data(id)
                .map_err(|error| error.to_string())?;
            Ok(deletion.cleanup_warning.map(|warning| {
                (
                    "memory.delete_cleanup_deferred".to_owned(),
                    format!(
                        "Project Memory data was deleted; page cleanup was deferred: {warning}"
                    ),
                )
            }))
        }
        _ => Err("not a switch of a Project's Memory".to_owned()),
    }
}

fn mutate_memory(
    node: &crate::node::NodeId,
    sessions_node: &dyn crate::node_access::NodeLink,
    database: &Path,
    checkout_path: &str,
    payload: &events::MemoryActionPayload,
    start: Option<super::memory_promotion::PromotionStart>,
    reserved: &dyn Fn(),
) -> Result<MemoryActionOutcome, String> {
    let identity = project_identity(sessions_node, node, checkout_path)?;
    let mut store =
        super::memory::open_memory_store(database).map_err(|error| error.to_string())?;
    let outcome = || MemoryActionOutcome {
        project_id: identity.id.clone(),
        was: None,
        diagnostic: None,
        unseen: None,
    };
    let number = payload.number;
    let named = || number.ok_or("The Memory action names no card");
    match payload.action {
        // Turning Memory on is accepting the disclosure the switch shows.
        MemoryAction::Enable | MemoryAction::Disable | MemoryAction::Delete => {
            // A deletion takes the cards, not the switch: a Project that was
            // on begins again from now, never from the conversations it just
            // let go, and one that was off is not turned on by default.
            let was = match store.project_enabled(&identity.id) {
                Ok(on) => Some(on),
                Err(hide_memory::MemoryError::ProjectMissing) => None,
                Err(error) => return Err(error.to_string()),
            };
            let diagnostic = switch_project(
                &mut store,
                &identity.id,
                &identity.root,
                node,
                payload.action,
            )?;
            if payload.action == MemoryAction::Delete
                && let Some(on) = was
            {
                store
                    .ensure_project(&identity.id, &identity.root, node.as_str())
                    .and_then(|()| store.set_enabled(&identity.id, on, on))
                    .map_err(|error| error.to_string())?;
            }
            Ok(MemoryActionOutcome {
                was,
                diagnostic,
                ..outcome()
            })
        }
        MemoryAction::Forget => {
            let number = named()?;
            let item = store
                .item_by_number(&identity.id, number)
                .map_err(|error| error.to_string())?
                .filter(|item| item.lifecycle != MemoryLifecycle::Tombstoned)
                .ok_or_else(|| format!("m{number} is no longer in this Project's Memory"))?;
            store
                .forget(&identity.id, &item.id)
                .map_err(|error| error.to_string())?;
            Ok(outcome())
        }
        // Steps the card back one change: a forgotten card returns, a
        // replaced text gives way to the one before it (B19, B24).
        MemoryAction::Undo => {
            let number = named()?;
            store
                .undo_card(&identity.id, number)
                .map_err(|error| match error {
                    hide_memory::MemoryError::Full => format!(
                        "m{number} cannot come back while this Project's Memory is full; forget another card first"
                    ),
                    error => error.to_string(),
                })?
                .ok_or_else(|| format!("m{number} has no change to undo"))?;
            Ok(outcome())
        }
        MemoryAction::Promote => {
            let start = start.ok_or("The promotion has no agent to start")?;
            let mut numbers = if payload.numbers.is_empty() {
                vec![named()?]
            } else {
                payload.numbers.clone()
            };
            numbers.sort_unstable();
            let number = *numbers.first().ok_or("The promotion names no cards")?;
            let unseen = super::memory_promotion::start_promotion(
                &mut store,
                &identity.id,
                &numbers,
                start,
                reserved,
            )?;
            Ok(MemoryActionOutcome {
                unseen: unseen.map(|(attempt, start)| (number, attempt, start)),
                ..outcome()
            })
        }
        MemoryAction::CardRight | MemoryAction::DocRight => {
            store
                .resolve_document_comparison(
                    &identity.id,
                    named()?,
                    payload.action == MemoryAction::CardRight,
                )
                .map_err(|error| error.to_string())?;
            Ok(outcome())
        }
        MemoryAction::Dismiss => {
            super::memory_promotion::dismiss_promotion(&mut store, &identity.id, named()?)?;
            Ok(outcome())
        }
        MemoryAction::Revive => {
            store
                .revive_card(&identity.id, named()?, super::memory::now_ms())
                .map_err(|error| error.to_string())?;
            Ok(outcome())
        }
        MemoryAction::Recheck => {
            let number = named()?;
            store
                .recheck(
                    &identity.id,
                    number,
                    hide_memory::Requester::Operator,
                    super::memory::now_ms(),
                )
                .map_err(|error| match error {
                    hide_memory::MemoryError::Refused("recheck_full") => format!(
                        "m{number} cannot be rechecked while {} cards wait on one",
                        hide_memory::RECHECK_LIMIT
                    ),
                    error => error.to_string(),
                })?;
            Ok(outcome())
        }
        MemoryAction::UndoChange => {
            let change = payload.change.ok_or("The undo names no change")?;
            store
                .undo_change(&identity.id, change, super::memory::now_ms())
                .map_err(|error| error.to_string())?;
            Ok(outcome())
        }
    }
}

/// The opened Project's switch, cards, the card shown in full and the
/// search's answer, read once.
fn load_opened_memory(
    node: &crate::node::NodeId,
    sessions_node: &dyn crate::node_access::NodeLink,
    database: &Path,
    checkout_path: &str,
    expanded: Option<u64>,
    search: Option<String>,
) -> Result<OpenedMemoryLoad, String> {
    let identity = project_identity(sessions_node, node, checkout_path)?;
    let empty = |project_id: String| OpenedMemoryLoad {
        project_id,
        state: None,
        rows: Vec::new(),
        promotions: Vec::new(),
        revisions: HashMap::new(),
        suggestions: Vec::new(),
        expanded: None,
        search: None,
        archived: Vec::new(),
    };
    if !MemoryStore::exists(database) {
        return Ok(empty(identity.id));
    }
    let store = MemoryStore::open_read_only(database).map_err(|error| error.to_string())?;
    let state = match store.project_state(&identity.id) {
        Ok(state) => state,
        Err(hide_memory::MemoryError::ProjectMissing) => return Ok(empty(identity.id)),
        Err(error) => return Err(error.to_string()),
    };
    let promotions = store
        .promotions(&identity.id)
        .map_err(|error| error.to_string())?;
    let suggestions = store
        .promotion_suggestions(
            &identity.id,
            super::memory::now_ms(),
            // The 제안 tab's cap on new suggestions replaces Memory's own
            // (PRD hide-ai-suggestions D-42); it keeps as many as it stores.
            crate::suggestions::policy::STORED_NEW_CAP,
        )
        .map_err(|error| error.to_string())?;
    // A card on its way into the documents, and one offered for them, whose
    // text the 제안 row shows when it opens.
    let previewed = suggestions
        .iter()
        .map(|suggestion| suggestion.number)
        .chain(promotions.iter().filter_map(|(number, promotion)| {
            matches!(
                promotion.state,
                hide_memory::PromotionState::Running
                    | hide_memory::PromotionState::PrOpen
                    | hide_memory::PromotionState::Building
                    | hide_memory::PromotionState::Ready
            )
            .then_some(*number)
        }))
        .collect::<std::collections::HashSet<_>>();
    let mut revisions = HashMap::new();
    let asked = store
        .asked_cards(&identity.id)
        .map_err(|error| error.to_string())?;
    let habits = store
        .habit_states(&identity.id, super::memory::now_ms())
        .map_err(|error| error.to_string())?;
    let rows = store
        .list_memories(&identity.id)
        .map_err(|error| error.to_string())?
        .into_iter()
        .filter(|item| item.aging != hide_memory::Aging::Archived)
        .map(|item| {
            let comparison = store
                .document_comparison(&identity.id, item.number)
                .map_err(|error| error.to_string())?;
            let preview = previewed.contains(&item.number);
            revisions.insert(item.number, item.revision);
            let mut row = memory_row(item, preview);
            row.document_comparison = comparison
                .as_ref()
                .map(crate::model::MemoryDocumentSnapshot::from);
            row.asked_sessions = asked.get(&row.number).copied();
            row.habit = habits
                .get(&row.number)
                .map(|habit| crate::model::MemoryHabitSnapshot {
                    sessions: habit.sessions,
                    given: habit.given,
                    repeated: habit.repeated,
                    quiet: habit.quiet,
                });
            Ok(row)
        })
        .collect::<Result<Vec<_>, String>>()?;
    let expanded = match expanded {
        Some(number) => match store
            .item_by_number(&identity.id, number)
            .map_err(|error| error.to_string())?
            .filter(|item| item.lifecycle != MemoryLifecycle::Tombstoned)
        {
            Some(item) => {
                let detail = store
                    .detail(&identity.id, &item.id)
                    .map_err(|error| error.to_string())?;
                Some(MemoryCardSnapshot {
                    number,
                    document_comparison: store
                        .document_comparison(&identity.id, number)
                        .map_err(|error| error.to_string())?,
                    body: item.body,
                    cited_paths: item.cited_paths,
                    sources: detail
                        .sources
                        .into_iter()
                        .map(|source| MemorySourceSnapshot {
                            provider_label: provider_label(&source.provider),
                            at_unix_ms: source.at_unix_ms,
                            human: source.human,
                            note: source.quote.filter(|_| {
                                !source.human && item.kind == hide_memory::CandidateKind::Habit
                            }),
                        })
                        .collect(),
                    previous: detail.previous.map(|previous| MemoryPreviousSnapshot {
                        body: previous.body,
                        changed_at_unix_ms: previous.changed_at_unix_ms,
                    }),
                    changes: store
                        .card_changes(&identity.id, number)
                        .map_err(|error| error.to_string())?
                        .into_iter()
                        .map(change_snapshot)
                        .collect(),
                })
            }
            None => None,
        },
        None => None,
    };
    let search = match search {
        Some(query) => Some(MemorySearchSnapshot {
            numbers: store
                .search(&identity.id, &query, hide_memory::SEARCH_RESULT_LIMIT)
                .map_err(|error| error.to_string())?
                .into_iter()
                .map(|item| item.number)
                .collect(),
            query,
        }),
        None => None,
    };
    let archived = store
        .archived_cards(&identity.id)
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(
            |(number, title, archived_at_unix_ms)| crate::model::MemoryArchivedSnapshot {
                number,
                title,
                archived_at_unix_ms,
            },
        )
        .collect();
    Ok(OpenedMemoryLoad {
        project_id: identity.id,
        state: Some(state),
        rows,
        promotions,
        revisions,
        suggestions,
        expanded,
        search,
        archived,
    })
}

/// A history row as the tab draws it: the change's own words, never its
/// stored data.
fn change_snapshot(change: hide_memory::CardChange) -> crate::model::MemoryChangeSnapshot {
    use crate::model::{MemoryChange, MemoryUndoBlocked};
    let data = &change.data;
    let count = |key: &str| data[key].as_u64();
    crate::model::MemoryChangeSnapshot {
        id: change.id,
        change: match change.kind {
            hide_memory::ChangeKind::Stale => MemoryChange::Stale,
            hide_memory::ChangeKind::Archive => MemoryChange::Archive,
            hide_memory::ChangeKind::Revive => MemoryChange::Revive,
            hide_memory::ChangeKind::Alias => MemoryChange::Alias {
                aliases: data["added"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|alias| alias.as_str().map(str::to_owned))
                    .collect(),
            },
            hide_memory::ChangeKind::Merge => MemoryChange::Merge {
                cards: data["absorbed"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|card| card["number"].as_u64())
                    .collect(),
            },
            hide_memory::ChangeKind::Recheck => MemoryChange::Recheck {
                by_agent: data["by"] == "agent",
                letters: count("letters"),
                unreadable: count("unreadable"),
            },
        },
        at_unix_ms: change.at_unix_ms,
        undone: change.undone_at_unix_ms.is_some(),
        undo_blocked: match change.undo_blocked {
            Some("superseded_by_later_change") => Some(MemoryUndoBlocked::LaterChange),
            Some("merged_card_changed") => Some(MemoryUndoBlocked::MergedCardChanged),
            Some("merged_card_gone") => Some(MemoryUndoBlocked::MergedCardGone),
            Some("recheck_finished") => Some(MemoryUndoBlocked::RecheckFinished),
            _ => None,
        },
    }
}

fn memory_row(item: hide_memory::MemoryItem, preview: bool) -> MemoryRowSnapshot {
    MemoryRowSnapshot {
        number: item.number,
        title: item.title,
        kind: card_kind(item.kind),
        body_preview: preview.then(|| item.body.chars().take(512).collect()),
        human_source_count: item.human_source_count,
        provided_session_count: item.provided_session_count,
        pull_count: item.pull_count,
        updated_at_unix_ms: item.updated_at_unix_ms,
        learned_at_unix_ms: item.learned_at_unix_ms,
        verifying: item.verifying,
        stale: item.aging == hide_memory::Aging::Stale,
        promotion: None,
        document_comparison: None,
        asked_sessions: None,
        habit: None,
    }
}

pub(crate) fn card_kind(kind: hide_memory::CandidateKind) -> MemoryCardKind {
    match kind {
        hide_memory::CandidateKind::Rule => MemoryCardKind::Rule,
        hide_memory::CandidateKind::Decision => MemoryCardKind::Decision,
        hide_memory::CandidateKind::Lesson => MemoryCardKind::Lesson,
        hide_memory::CandidateKind::Fact => MemoryCardKind::Fact,
        hide_memory::CandidateKind::Preference => MemoryCardKind::Preference,
        hide_memory::CandidateKind::Habit => MemoryCardKind::Habit,
    }
}

/// A source's runtime as the screens name it; a card `hide memory add`
/// wrote names the agent that added it only by Hide.
fn provider_label(provider: &str) -> String {
    if let Some(name) = hide_agent_adapter::copy_name(provider) {
        return name;
    }
    match hide_session::Agent::from_kind(provider) {
        Some(agent) => {
            let descriptor = agent.adapter();
            descriptor
                .sidebar_label
                .unwrap_or(descriptor.engine_kind)
                .to_owned()
        }
        None => "Hide".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hide_memory::{AnalysisBatch, Candidate, CandidateKind, CandidateRelation};

    #[test]
    fn a_read_shows_the_expanded_card_with_its_sources_and_the_search_answer() {
        assert_eq!(provider_label("manual"), "Hide");
        assert_eq!(provider_label("unknown-runtime"), "Hide");
        assert_eq!(provider_label("codex"), "Codex");
        // P1-2: the row expanded in place and the screen's search.
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        let root = hide_platform::fs::identity::canonical(root)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let node: Arc<dyn crate::node_access::NodeLink> =
            Arc::new(hide_node::Local::new(Some(temp.path().join("home"))));
        let identity = project_identity(node.as_ref(), &crate::node::test_node(), &root).unwrap();
        let database = temp.path().join("memory.sqlite3");
        let mut store = MemoryStore::open(&database).unwrap();
        store
            .ensure_project(&identity.id, &identity.root, crate::node::TEST_NODE)
            .unwrap();
        store.set_enabled(&identity.id, true, true).unwrap();
        store
            .apply_candidates(
                &AnalysisBatch {
                    id: "b".to_owned(),
                    project_id: identity.id.clone(),
                    provider: "cursor".to_owned(),
                    analysis_provider: "codex".to_owned(),
                    session_id: "s-1".to_owned(),
                    content_hash: "h".to_owned(),
                    created_at_unix_ms: 1,
                },
                &[Candidate {
                    text: "Run tests with nextest before a merge".to_owned(),
                    title: "Tests run with nextest".to_owned(),
                    aliases: vec!["테스트".to_owned()],
                    kind: CandidateKind::Rule,
                    confidence: 0.9,
                    salience: 0.9,
                    source_offsets: vec![4],
                    human_offsets: vec![4],
                    source_times: [(4, 77)].into(),
                    source_words: Default::default(),
                    cited_paths: vec!["docs/TESTING.md".to_owned()],
                    relation: CandidateRelation::New,
                }],
            )
            .unwrap();
        drop(store);
        let read = |expanded, search: Option<&str>| {
            load_opened_memory(
                &crate::node::test_node(),
                node.as_ref(),
                &database,
                &root,
                expanded,
                search.map(str::to_owned),
            )
            .unwrap()
        };

        let load = read(Some(1), Some("테스트"));
        assert!(load.state.unwrap().enabled);
        assert_eq!(load.rows.len(), 1);
        assert_eq!(load.rows[0].kind, MemoryCardKind::Rule);
        assert_eq!(
            load.expanded,
            Some(MemoryCardSnapshot {
                document_comparison: None,
                number: 1,
                body: "Run tests with nextest before a merge".to_owned(),
                cited_paths: vec!["docs/TESTING.md".to_owned()],
                sources: vec![MemorySourceSnapshot {
                    provider_label: "cursor".to_owned(),
                    at_unix_ms: Some(77),
                    human: true,
                    note: None,
                }],
                previous: None,
                changes: Vec::new(),
            })
        );
        assert_eq!(
            load.search,
            Some(MemorySearchSnapshot {
                query: "테스트".to_owned(),
                numbers: vec![1],
            })
        );

        let load = read(Some(9), None);
        assert_eq!(
            load.expanded, None,
            "a card that is not there shows nothing"
        );
        assert_eq!(load.search, None);

        // The writer's real SQLite failure must leave both the switch and
        // existing cards intact, including when the same action is retried.
        let saved_database = temp.path().join("saved-memory.sqlite3");
        std::fs::rename(&database, &saved_database).unwrap();
        std::fs::create_dir(&database).unwrap();
        for action in [MemoryAction::Disable, MemoryAction::Enable] {
            let payload = events::MemoryActionPayload {
                workspace_id: "project".to_owned(),
                action,
                number: None,
                numbers: Vec::new(),
                change: None,
            };
            assert!(
                mutate_memory(
                    &crate::node::test_node(),
                    node.as_ref(),
                    &database,
                    &root,
                    &payload,
                    None,
                    &|| (),
                )
                .is_err()
            );
        }
        std::fs::remove_dir(&database).unwrap();
        std::fs::rename(saved_database, &database).unwrap();
        let unchanged = read(Some(1), None);
        assert!(unchanged.state.unwrap().enabled);
        assert_eq!(unchanged.rows.len(), 1);
        assert_eq!(
            unchanged.expanded.unwrap().body,
            "Run tests with nextest before a merge"
        );

        // Deleting takes the cards and leaves the switch as it was.
        for on in [true, false] {
            MemoryStore::open(&database)
                .unwrap()
                .set_enabled(&identity.id, on, true)
                .unwrap();
            mutate_memory(
                &crate::node::test_node(),
                node.as_ref(),
                &database,
                &root,
                &events::MemoryActionPayload {
                    workspace_id: "project".to_owned(),
                    action: MemoryAction::Delete,
                    number: None,
                    numbers: Vec::new(),
                    change: None,
                },
                None,
                &|| (),
            )
            .unwrap();
            let emptied = read(None, None);
            assert_eq!(emptied.state.unwrap().enabled, on);
            assert!(emptied.rows.is_empty());
        }
    }

    #[test]
    fn a_read_that_fails_is_read_again_and_unreadable_only_once_it_keeps_failing() {
        use crate::runtime::tests::wait_for;
        let folder = tempfile::tempdir().unwrap();
        let root = hide_platform::fs::identity::canonical(folder.path())
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let mut runtime = crate::runtime::tests::runtime();
        runtime.ingest_session(Ok(crate::sidebar::owned_label_fixture(json!({
            "agents": [{"pane_id":"w1:p1", "agent":"codex", "agent_status":"working",
                        "state_change_seq":10, "cwd":root}],
            "workspaces":[{"workspace_id":"w1","label":"Alpha"}],
            "tabs":[{"workspace_id":"w1","tab_id":"w1:t1","label":"1"}],
            "panes":[{"pane_id":"w1:p1","cwd":root}],
            "layouts":[{"workspace_id":"w1","tab_id":"w1:t1","zoomed":false,
                        "area":{"x":0,"y":0,"width":80,"height":24},"focused_pane_id":"w1:p1",
                        "panes":[{"pane_id":"w1:p1","rect":{"x":0,"y":0,"width":80,"height":24}}],
                        "splits":[]}]
        }))
        .unwrap()));
        let workspace = runtime.snapshot.navigator.workspaces[0].id.clone();
        let database = runtime.memory_database_path();
        let unreadable = |database: &Path| {
            for suffix in ["", "-wal", "-shm"] {
                let mut path = database.as_os_str().to_owned();
                path.push(suffix);
                let _ = std::fs::remove_file(path);
            }
            std::fs::write(database, b"not a database").unwrap();
        };
        unreadable(&database);
        let runtime = Arc::new(Mutex::new(runtime));
        runtime.lock().unwrap().install_worker_context(
            Arc::downgrade(&runtime),
            crate::handle::ChangeNotifier::noop(),
        );
        // The read in flight has landed with `failures` failed in a row.
        let landed = |failures| {
            wait_for("the read to land", || {
                let guard = runtime.lock().unwrap();
                !guard.project_memory.reads.in_flight
                    && guard.project_memory.reads.failures == failures
            });
            let guard = runtime.lock().unwrap();
            let project = guard
                .snapshot
                .memory
                .as_ref()
                .unwrap()
                .project
                .clone()
                .unwrap();
            (project, guard.project_memory.reads.retry_at_unix_ms)
        };
        let tick = |at| runtime.lock().unwrap().tick_async_operations(at);

        runtime.lock().unwrap().open_project_memory(Some(workspace));
        let (project, retry_at) = landed(1);
        let retry_at = retry_at.expect("a failed read is tried again");
        assert!(project.loading && project.unavailable.is_none());
        tick(retry_at - 1);
        assert_eq!(landed(1).1, Some(retry_at), "not before its wait ran out");
        tick(retry_at);
        let (project, second) = landed(2);
        assert!(project.loading && project.unavailable.is_none());
        let second = second.unwrap();
        assert!(
            second >= retry_at + READ_RETRY_FIRST_MS,
            "each wait is twice the one before"
        );

        // The store answers again: the next read lands the list.
        std::fs::remove_file(&database).unwrap();
        let identity = project_identity(
            &hide_node::Local::of_process(),
            &crate::node::test_node(),
            &root,
        )
        .unwrap();
        let store = MemoryStore::open(&database).unwrap();
        store
            .ensure_project(&identity.id, &identity.root, crate::node::TEST_NODE)
            .unwrap();
        drop(store);
        tick(second);
        let (project, retry_at) = landed(0);
        assert!(!project.loading && project.unavailable.is_none());
        assert_eq!(retry_at, None);

        // A read that keeps failing is unreadable after its retries.
        unreadable(&database);
        runtime.lock().unwrap().refresh_project_memory();
        for failures in 1..=READ_RETRIES {
            let (project, retry_at) = landed(failures);
            assert_eq!(project.unavailable, None);
            tick(retry_at.unwrap());
        }
        let (project, retry_at) = landed(0);
        assert_eq!(
            project.unavailable,
            Some(MemoryUnavailableSnapshot::Unreadable)
        );
        assert_eq!(retry_at, None, "the operator's 다시 읽기 reads it again");
    }

    #[test]
    fn migration_keeps_the_index_usable_cards_and_promotion_questions_on_a_read() {
        // B28-B32.
        use crate::model::{MemoryPromotionSnapshot, MemoryPromotionState};
        use hide_memory::{Promotion, PromotionState};
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        let root = hide_platform::fs::identity::canonical(root)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let node: Arc<dyn crate::node_access::NodeLink> =
            Arc::new(hide_node::Local::new(Some(temp.path().join("home"))));
        let identity = project_identity(node.as_ref(), &crate::node::test_node(), &root).unwrap();
        let database = temp.path().join("memory.sqlite3");
        let mut store = MemoryStore::open(&database).unwrap();
        store
            .ensure_project(&identity.id, &identity.root, crate::node::TEST_NODE)
            .unwrap();
        store.set_enabled(&identity.id, true, true).unwrap();
        let card = |text: &str, kind, human: Vec<u64>| Candidate {
            text: text.to_owned(),
            title: text.to_owned(),
            aliases: Vec::new(),
            kind,
            confidence: 0.9,
            salience: 0.9,
            source_offsets: human.clone(),
            human_offsets: human,
            source_times: Default::default(),
            source_words: Default::default(),
            cited_paths: Vec::new(),
            relation: CandidateRelation::New,
        };
        store
            .apply_candidates(
                &AnalysisBatch {
                    id: "b".to_owned(),
                    project_id: identity.id.clone(),
                    provider: "codex".to_owned(),
                    analysis_provider: "codex".to_owned(),
                    session_id: "s-1".to_owned(),
                    content_hash: "h".to_owned(),
                    created_at_unix_ms: 1,
                },
                &[
                    card("Lint runs before tests", CandidateKind::Rule, vec![1, 2]),
                    card(
                        "Releases are tagged on main",
                        CandidateKind::Decision,
                        vec![3],
                    ),
                    Candidate {
                        text: "한".repeat(700),
                        ..card(
                            "Migrations never rewrite a column",
                            CandidateKind::Lesson,
                            vec![4],
                        )
                    },
                    card(
                        "The service listens on port 8080",
                        CandidateKind::Fact,
                        vec![5, 6],
                    ),
                ],
            )
            .unwrap();
        // The operator said card 1 in a second session too, and the check
        // before a suggestion passed: it is offered (D-10, D-11).
        let first = store.item_by_number(&identity.id, 1).unwrap().unwrap();
        store
            .apply_candidates(
                &AnalysisBatch {
                    id: "b-2".to_owned(),
                    project_id: identity.id.clone(),
                    provider: "codex".to_owned(),
                    analysis_provider: "codex".to_owned(),
                    session_id: "s-2".to_owned(),
                    content_hash: "h-2".to_owned(),
                    created_at_unix_ms: 2,
                },
                &[Candidate {
                    relation: CandidateRelation::Same {
                        target_id: first.id,
                    },
                    ..card("Lint runs before tests", CandidateKind::Rule, vec![1])
                }],
            )
            .unwrap();
        store.mark_promotion_checked(&identity.id, 1, 1).unwrap();
        let promotion = |state, pr_number| Promotion {
            state,
            revision: 1,
            attempt: 1,
            agent_id: Some("agent-1".to_owned()),
            branch: Some("hide-memory-m1".to_owned()),
            pr_number,
            repository: None,
            target_path: None,
            started_at_unix_ms: 1,
            updated_at_unix_ms: 1,
            failure: None,
            building_branch: None,
        };
        store
            .set_promotion(&identity.id, 2, &promotion(PromotionState::Failed, None))
            .unwrap();
        store
            .set_promotion(
                &identity.id,
                3,
                &promotion(PromotionState::PrOpen, Some(924)),
            )
            .unwrap();
        let before_index = store
            .retrieve(&hide_memory::RetrievalQuery::session_start(&identity.id))
            .unwrap()
            .items;
        let before_suggestions = store.promotion_suggestions(&identity.id, 1000, 3).unwrap();
        drop(store);
        // Reproduce each historical schema, including removal of every v17
        // addition. A version number alone is not a migration fixture.
        for version in [16, 11] {
            let connection = rusqlite::Connection::open(&database).unwrap();
            connection
                .execute_batch(
                    "DROP TABLE analysis_admissions; DROP TABLE analysis_holds;
DROP TRIGGER recheck_ends_on_check; DROP TRIGGER recheck_ends_on_change;
DROP TABLE card_changes; DROP TABLE card_misses; DROP TABLE repeat_requests; DROP TABLE split_pairs;
ALTER TABLE memory_items DROP COLUMN aging; ALTER TABLE memory_items DROP COLUMN aging_clock_ms;
ALTER TABLE memory_items DROP COLUMN last_given_at_ms; ALTER TABLE memory_items DROP COLUMN recheck_at_ms;
ALTER TABLE projects DROP COLUMN aged_at_ms; ALTER TABLE injection_receipts DROP COLUMN kind;
DROP TRIGGER memory_projection_memory_items_insert;
DROP TRIGGER memory_projection_memory_items_update;
DROP TRIGGER memory_projection_memory_items_delete;
DROP TRIGGER memory_projection_memory_revisions_insert;
DROP TRIGGER memory_projection_memory_revisions_update;
DROP TRIGGER memory_projection_memory_revisions_delete;
DROP TRIGGER memory_projection_memory_fts_content_insert;
DROP TRIGGER memory_projection_memory_fts_content_update;
DROP TRIGGER memory_projection_memory_fts_content_delete;
DROP TABLE analysis_progress; DROP TABLE analysis_queue; DROP TABLE analysis_proposals;
DROP TABLE correction_checks; DROP TABLE memory_contexts; DROP TABLE receipt_contexts;
DROP TABLE memory_projection_state; DROP TABLE analysis_schedule; DROP TABLE input_failures;
ALTER TABLE projects DROP COLUMN evictions_seen_at_ms; ALTER TABLE projects DROP COLUMN answered_at_ms;
ALTER TABLE memory_sources DROP COLUMN words;
PRAGMA user_version=16;",
                )
                .unwrap();
            if version == 16 {
                // Recover only skipped short analysis, preserving completed
                // analysis and the independent receipt reader's cursor.
                for (session, humans) in [("short", 2), ("s-1", 2), ("empty", 0), ("long", 3)] {
                    connection.execute(
                        "INSERT INTO session_cursors(project_id,provider,session_id,byte_offset,pending_bytes,last_content_hash,updated_at_ms,operator_events) VALUES(?1,'codex',?2,64,x'','source-hash',1,?3)",
                        rusqlite::params![identity.id, session, humans],
                    ).unwrap();
                }
                connection.execute(
                    "INSERT INTO receipt_cursors(project_id,provider,session_id,byte_offset,pending_bytes,last_content_hash,updated_at_ms,operator_events) VALUES(?1,'codex','short',64,x'','receipt-hash',1,2)",
                    [&identity.id],
                ).unwrap();
            }
            if version == 11 {
                connection.execute_batch("DROP TRIGGER card_holds_follow_card; DROP TABLE card_holds; DROP TABLE stale_reports; DROP TABLE card_comparisons; DROP TABLE promotion_batches; ALTER TABLE memory_revisions DROP COLUMN docs_compared; ALTER TABLE card_promotions DROP COLUMN repository; PRAGMA user_version=11;").unwrap();
            }
            drop(connection);
            let store = super::memory::open_memory_store(&database).unwrap();
            assert_eq!(
                store
                    .retrieve(&hide_memory::RetrievalQuery::session_start(&identity.id))
                    .unwrap()
                    .items,
                before_index
            );
            assert_eq!(
                store.promotion_suggestions(&identity.id, 1000, 3).unwrap(),
                before_suggestions
            );
            assert_eq!(
                store.pending_cards(&identity.id, 1000, 4).unwrap().len(),
                if version == 11 { 4 } else { 0 }
            );
            assert!(
                store
                    .load_cursor(
                        hide_memory::CursorReader::Analysis,
                        &identity.id,
                        "codex",
                        "short"
                    )
                    .unwrap()
                    .is_none()
            );
            for session in ["s-1", "empty", "long"] {
                assert_eq!(
                    store
                        .load_cursor(
                            hide_memory::CursorReader::Analysis,
                            &identity.id,
                            "codex",
                            session
                        )
                        .unwrap()
                        .unwrap()
                        .byte_offset,
                    64
                );
            }
            assert_eq!(
                store
                    .load_cursor(
                        hide_memory::CursorReader::Receipts,
                        &identity.id,
                        "codex",
                        "short"
                    )
                    .unwrap()
                    .unwrap()
                    .byte_offset,
                64
            );
            drop(store);
            let backup = rusqlite::Connection::open_with_flags(
                database.with_file_name("memory.sqlite3.v16-backup"),
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .unwrap();
            assert_eq!(
                backup
                    .pragma_query_value(None, "user_version", |row| row.get::<_, u64>(0))
                    .unwrap(),
                16
            );
            assert_eq!(
                backup
                    .query_row("SELECT COUNT(*) FROM memory_items", [], |row| row
                        .get::<_, u64>(0))
                    .unwrap(),
                4
            );
            assert_eq!(
                backup
                    .query_row(
                        "SELECT byte_offset FROM session_cursors WHERE session_id='short'",
                        [],
                        |row| row.get::<_, u64>(0)
                    )
                    .unwrap(),
                64
            );
        }
        let load = load_opened_memory(
            &crate::node::test_node(),
            node.as_ref(),
            &database,
            &root,
            None,
            None,
        )
        .unwrap();
        // A card offered for the documents carries its text for the 제안 row.
        let offered = load
            .suggestions
            .iter()
            .map(|suggestion| suggestion.number)
            .collect::<Vec<_>>();

        let mut runtime = crate::runtime::tests::runtime();
        runtime.ingest_session(Ok(crate::runtime::tests::context_payload()));
        let workspace = runtime.snapshot.navigator.workspaces[0].id.clone();
        runtime.open_project_memory(Some(workspace));
        let generation = runtime.project_memory.reads.begin().unwrap();
        runtime.project_memory.promotions = Default::default();
        assert!(runtime.ingest_project_memory(generation, Ok(load)));

        let project = runtime
            .snapshot
            .memory
            .as_ref()
            .unwrap()
            .project
            .as_ref()
            .unwrap();
        let mut promotions = project
            .rows
            .iter()
            .map(|row| {
                (
                    row.number,
                    row.promotion.as_ref().map(|promotion| promotion.state),
                )
            })
            .collect::<Vec<_>>();
        promotions.sort_by_key(|(number, _)| *number);
        assert_eq!(
            promotions,
            vec![
                (1, None),
                (2, Some(MemoryPromotionState::Failed)),
                (3, Some(MemoryPromotionState::PrOpen)),
                (4, None),
            ]
        );
        assert_eq!(
            project
                .rows
                .iter()
                .find(|row| row.number == 3)
                .unwrap()
                .body_preview,
            Some("한".repeat(512))
        );
        assert!(
            project
                .rows
                .iter()
                .filter(|row| row.number != 3)
                .all(|row| row.body_preview.is_some() == offered.contains(&row.number))
        );
        assert_eq!(
            project
                .rows
                .iter()
                .find(|row| row.number == 3)
                .unwrap()
                .promotion,
            Some(MemoryPromotionSnapshot {
                state: MemoryPromotionState::PrOpen,
                pr_url: None,
                pr_reference: None,
                started_at_unix_ms: 1,
                agent: None,
                pr_number: Some(924),
                target_path: None,
                github_failure: None,
                branch: Some("hide-memory-m1".into()),
                failure: None,
            })
        );
        assert_eq!(
            project.questions,
            vec![
                MemoryQuestionSnapshot::Failed {
                    number: 2,
                    title: "Releases are tagged on main".to_owned(),
                    start_failure: None,
                },
                MemoryQuestionSnapshot::Promote {
                    number: 1,
                    title: "Lint runs before tests".to_owned(),
                    human_session_count: 2,
                    pulled_session_count: 0,
                },
            ],
            "a fact is never suggested, an open pull request asks nothing"
        );
        assert_eq!(project.usable_cards, 4);
        let mut store = MemoryStore::open(&database).unwrap();
        // D08 permits rule/lesson/decision corrections, never an unsupported
        // Fact action. Confirmed corrections remain usable while unresolved
        // comparisons are withheld, including a fact without a promotion action.
        for number in [2, 3] {
            store
                .set_promotion(
                    &identity.id,
                    number,
                    &promotion(PromotionState::Dismissed, None),
                )
                .unwrap();
        }
        for authority in [
            hide_memory::DocumentAuthority::CardNewer,
            hide_memory::DocumentAuthority::Ask,
        ] {
            for number in 1..=4 {
                store
                    .set_document_comparison(
                        &identity.id,
                        number,
                        1,
                        &hide_memory::DocumentComparison {
                            authority,
                            document: "AGENTS.md".into(),
                            document_text: "Repository rule".into(),
                            document_at_unix_ms: None,
                            operator_text: "Operator decision".into(),
                            operator_at_unix_ms: Some(1),
                            source_session: Some("s-1".into()),
                            document_sentence: None,
                            replacement: None,
                        },
                    )
                    .unwrap();
            }
            let load = load_opened_memory(
                &crate::node::test_node(),
                node.as_ref(),
                &database,
                &root,
                Some(4),
                None,
            )
            .unwrap();
            assert!(
                load.expanded
                    .as_ref()
                    .unwrap()
                    .document_comparison
                    .is_some()
            );
            let generation = runtime.project_memory.reads.begin().unwrap();
            assert!(runtime.ingest_project_memory(generation, Ok(load)));
            let project = runtime
                .snapshot
                .memory
                .as_ref()
                .unwrap()
                .project
                .as_ref()
                .unwrap();
            let numbers = project
                .questions
                .iter()
                .map(|question| match question {
                    MemoryQuestionSnapshot::DocsDisagree { number, .. } => *number,
                    _ => panic!("only eligible document questions"),
                })
                .collect::<Vec<_>>();
            assert_eq!(numbers.len(), 3);
            assert!(numbers.iter().all(|number| [1, 2, 3].contains(number)));
            let confirmed = authority == hide_memory::DocumentAuthority::CardNewer;
            assert_eq!(project.usable_cards, if confirmed { 4 } else { 0 });
            let injected = store
                .retrieve(&hide_memory::RetrievalQuery::prompt(
                    &identity.id,
                    "service port",
                    vec![],
                ))
                .unwrap();
            assert_eq!(injected.items.len(), usize::from(confirmed));
            if confirmed {
                assert!(
                    injected.items[0]
                        .text
                        .contains("Pending document update: AGENTS.md")
                );
            }
        }
        store
            .set_promotion(
                &identity.id,
                1,
                &promotion(PromotionState::ClosedUnmerged, Some(925)),
            )
            .unwrap();
        let load = load_opened_memory(
            &crate::node::test_node(),
            node.as_ref(),
            &database,
            &root,
            None,
            None,
        )
        .unwrap();
        let generation = runtime.project_memory.reads.begin().unwrap();
        assert!(runtime.ingest_project_memory(generation, Ok(load)));
        let project = runtime
            .snapshot
            .memory
            .as_ref()
            .unwrap()
            .project
            .as_ref()
            .unwrap();
        assert!(
            project
                .rows
                .iter()
                .find(|row| row.number == 1)
                .unwrap()
                .promotion
                .is_none()
        );
        assert!(!project.questions.iter().any(|question| matches!(
            question,
            MemoryQuestionSnapshot::DocsDisagree { number: 1, .. }
        )));
        store.set_enabled(&identity.id, false, false).unwrap();
        let load = load_opened_memory(
            &crate::node::test_node(),
            node.as_ref(),
            &database,
            &root,
            None,
            None,
        )
        .unwrap();
        let generation = runtime.project_memory.reads.begin().unwrap();
        assert!(runtime.ingest_project_memory(generation, Ok(load)));
        let project = runtime
            .snapshot
            .memory
            .as_ref()
            .unwrap()
            .project
            .as_ref()
            .unwrap();
        assert!(!project.enabled);
        assert_eq!(
            project.usable_cards, 0,
            "disabled cards are saved but never injectable"
        );
        assert_eq!(project.rows.len(), 4);
    }

    #[test]
    fn an_unbuilt_card_is_asked_once_and_a_building_or_kept_card_asks_nothing() {
        // A decision the code does not have yet is not a document to
        // correct: a card another branch builds waits for that work, one
        // nothing builds is asked about once, and one the operator kept is
        // not asked again, its document disagreement included.
        use crate::model::MemoryPromotionState;
        use hide_memory::{Promotion, PromotionState};
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        let root = hide_platform::fs::identity::canonical(root)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let node: Arc<dyn crate::node_access::NodeLink> =
            Arc::new(hide_node::Local::new(Some(temp.path().join("home"))));
        let identity = project_identity(node.as_ref(), &crate::node::test_node(), &root).unwrap();
        let database = temp.path().join("memory.sqlite3");
        let mut store = MemoryStore::open(&database).unwrap();
        store
            .ensure_project(&identity.id, &identity.root, crate::node::TEST_NODE)
            .unwrap();
        store.set_enabled(&identity.id, true, true).unwrap();
        let decision = |text: &str, offset| Candidate {
            text: text.to_owned(),
            title: text.to_owned(),
            aliases: Vec::new(),
            kind: CandidateKind::Decision,
            confidence: 0.9,
            salience: 0.9,
            source_offsets: vec![offset],
            human_offsets: vec![offset],
            source_times: Default::default(),
            source_words: Default::default(),
            cited_paths: Vec::new(),
            relation: CandidateRelation::New,
        };
        store
            .apply_candidates(
                &AnalysisBatch {
                    id: "b".to_owned(),
                    project_id: identity.id.clone(),
                    provider: "codex".to_owned(),
                    analysis_provider: "codex".to_owned(),
                    session_id: "s-1".to_owned(),
                    content_hash: "h".to_owned(),
                    created_at_unix_ms: 1,
                },
                &[
                    decision("Backlog follows one issue source", 1),
                    decision("Missed work offers one button", 2),
                    decision("Overview groups tasks by device", 3),
                ],
            )
            .unwrap();
        let ended = |state, failure: Option<&str>, building_branch: Option<&str>| Promotion {
            state,
            revision: 1,
            attempt: 1,
            agent_id: Some("agent-1".to_owned()),
            branch: Some("hide-memory-m1".to_owned()),
            pr_number: None,
            repository: None,
            target_path: building_branch.map(|_| "docs/UI_BEHAVIOR.md".to_owned()),
            started_at_unix_ms: 1,
            updated_at_unix_ms: 1,
            failure: failure.map(str::to_owned),
            building_branch: building_branch.map(str::to_owned),
        };
        store
            .set_promotion(
                &identity.id,
                1,
                &ended(
                    PromotionState::Unbuilt,
                    Some("  백로그 출처 선택이 아직 없음 "),
                    None,
                ),
            )
            .unwrap();
        store
            .set_promotion(
                &identity.id,
                2,
                &ended(PromotionState::Building, None, Some("feat/overview")),
            )
            .unwrap();
        store
            .set_promotion(&identity.id, 3, &ended(PromotionState::Kept, None, None))
            .unwrap();
        for number in 1..=3 {
            store
                .set_document_comparison(
                    &identity.id,
                    number,
                    1,
                    &hide_memory::DocumentComparison {
                        authority: hide_memory::DocumentAuthority::CardNewer,
                        document: "docs/AI_PROVIDERS.md".into(),
                        document_text: "Issue drafts".into(),
                        document_at_unix_ms: None,
                        operator_text: "Operator decision".into(),
                        operator_at_unix_ms: Some(1),
                        source_session: Some("s-1".into()),
                        document_sentence: None,
                        replacement: None,
                    },
                )
                .unwrap();
        }
        let mut runtime = crate::runtime::tests::runtime();
        runtime.ingest_session(Ok(crate::runtime::tests::context_payload()));
        let workspace = runtime.snapshot.navigator.workspaces[0].id.clone();
        runtime.open_project_memory(Some(workspace));
        let read = |runtime: &mut Runtime| {
            let load = load_opened_memory(
                &crate::node::test_node(),
                node.as_ref(),
                &database,
                &root,
                None,
                None,
            )
            .unwrap();
            let generation = runtime.project_memory.reads.begin().unwrap();
            assert!(runtime.ingest_project_memory(generation, Ok(load)));
            runtime
                .snapshot
                .memory
                .as_ref()
                .unwrap()
                .project
                .clone()
                .unwrap()
        };

        let project = read(&mut runtime);
        assert_eq!(
            project.questions,
            vec![MemoryQuestionSnapshot::Unbuilt {
                number: 1,
                title: "Backlog follows one issue source".to_owned(),
                reason: Some("백로그 출처 선택이 아직 없음".to_owned()),
            }]
        );
        let promotion = |number| {
            project
                .rows
                .iter()
                .find(|row| row.number == number)
                .unwrap()
                .promotion
                .clone()
        };
        let building = promotion(2).unwrap();
        assert_eq!(
            (building.state, building.pr_number, building.target_path),
            (
                MemoryPromotionState::Building,
                None,
                Some("docs/UI_BEHAVIOR.md".to_owned())
            )
        );
        assert_eq!(promotion(3), None, "a kept card is an ordinary card");

        // 그대로 두기 keeps the unbuilt card: nothing is asked any more.
        super::super::memory_promotion::dismiss_promotion(&mut store, &identity.id, 1).unwrap();
        assert_eq!(
            store.promotions(&identity.id).unwrap()[0].1.state,
            PromotionState::Kept
        );
        assert!(read(&mut runtime).questions.is_empty());
    }
}

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub(crate) mod access;
mod account_reports;
mod account_sign_in;
mod agent_areas;
mod agent_asks;
pub(crate) mod agent_catalog;
pub(crate) mod agent_choice;
mod agent_close;
mod agent_commands;
mod agent_definitions;
mod agent_profiles;
pub(crate) mod automations;
pub(crate) use agent_definitions::settle_and_hand_off;
mod add_project;
mod agent_groups;
mod agent_hook_status;
mod agent_permission;
pub(crate) mod agent_show;
mod agent_sleep;
mod agents;
mod appearance;
mod asks_answer;
mod attachments;
mod backlog;
mod base_push;
mod blocked_children;
mod branch_card;
mod branch_decision;
mod checkout_git;
mod checks_wait;
mod child_ends;
mod clone;
mod closed_registrations;
pub(crate) use asks_answer::{AsksAnswerPayload, AsksTakeBackPayload};
pub(crate) use bot_week::BotWeek;
pub(crate) use closed_registrations::settle_reopen;
pub(crate) use core_calls::SENDER_NOT_REGISTERED;
pub use desk::AskedCall;
pub(crate) use desk::DeskBodyRead;
pub(crate) use desk::labels::ThreadRead;
pub(crate) use desk::{MissionInput, PeerBots, SeatGone, bot_message_passes};
pub(crate) use input_queue::ThreadInterruptPayload;
pub use session_thread::page_parts as thread_page_parts;
pub use session_thread::{FoundWords, RecordHit, RecordUnread, find_in_record};
pub(crate) use session_thread::{
    ThreadInputPayload, ThreadInputReply, ThreadReference, ThreadSwitchPayload, address_replies,
    page_sessions,
};
mod bot_week;
mod control_lane;
mod core_calls;
pub(crate) mod delivery;
mod desk;
pub(crate) use desk::thread_end::SessionsEnd;
mod detail;
mod device_analytics;
mod device_catalog;
mod device_names;
mod device_sign_in;
pub(crate) mod device_switch;
mod devices;
mod disk_sweep;
mod documents;
mod drawn_ahead;
mod editor;
mod events;
mod fetch;
mod first_run;
mod github_poll;
mod gone_worktrees;
pub(crate) mod group_starts;
mod guardrails;
mod heal_letters;
mod herdr_import;
mod home_retire;
mod hosts;
mod human_turn;
mod in_background;
mod inbound;
pub(crate) mod input_queue;
mod issues;
mod kit;
mod kit_store;
mod ledger_walk;
pub(crate) mod leftover;
pub(crate) mod links;
pub(crate) mod look;
mod machine_profiles;
pub(crate) mod memory;
pub(crate) mod memory_analysis;
mod memory_branch;
pub(crate) mod memory_evidence;
mod memory_habits;
pub(crate) mod memory_promotion;
mod memory_verify;
pub(crate) mod mission_asks;
pub(crate) mod mission_brief;
mod mission_cleanup;
pub(crate) mod mission_criteria;
pub(crate) mod mission_events;
pub(crate) mod mission_gates;
pub(crate) mod mission_halt;
mod mission_health;
pub(crate) mod mission_landing;
pub(crate) mod mission_net;
mod mission_outside;
mod mission_pull;
mod mission_report;
pub(crate) mod mission_stills;
pub(crate) mod mission_views;
pub(crate) mod mission_work;
pub(crate) mod missions;
mod op_timing;
mod operations;
pub(crate) mod output_language;
mod overview_graph;
mod own_devices;
mod pair_view;
mod pane_command;
mod pane_floor;
pub(crate) mod pane_move;
mod pane_move_preview;
mod pane_prediction;
mod pane_reopen;
mod pane_viewing;
mod peer_devices;
pub(crate) mod plans;
pub(crate) mod project_memory;
mod project_open;
mod project_settings;
mod project_tasks;
mod projects;
mod seen_agents;
pub(crate) mod spawn_folder;
pub(crate) mod spawn_group;
pub(crate) use projects::CheckoutKind;
mod ps;
mod pull_requests;
mod read_ahead;
mod recent_checkouts;
mod recent_places;
mod rename;
mod request_view;
mod session;
pub(crate) mod session_archive;
mod session_cards;
mod session_command;
mod session_names;
mod session_state;
mod session_thread;
mod settings_copy;
mod snapshot_delta;
mod ssh_hosts;
pub(crate) mod start_hook;
mod status_cells;
mod store_cli;
mod strays;
mod suggestion_apply;
mod suggestion_evidence;
mod suggestion_memory;
pub(crate) mod suggestions;
mod tab_focus;
mod temporary_projects;
mod terminal;
mod terminal_input;
mod todo_command;
mod todos;
mod tree_close;
mod tree_reopen;
pub(crate) mod turn_answer;
pub(crate) mod typed_input;
#[cfg(test)]
pub(crate) use status_cells::Cell as StatusCell;
pub(crate) use status_cells::{
    StatusRing, child_subject as status_subject_child, letter_subject as status_subject_letter,
    recipient_key as status_recipient, render as status_text, with_status,
};
mod held_letters;
mod html_views;
mod unseen_views;
pub(crate) mod usage_ledger;
mod usage_limit;
mod view_areas;
mod view_callers;
mod view_feedback;
mod view_sessions;
pub(crate) mod wait_runs;
mod waits;
mod worker_resume;
mod workspace_control;
mod workspace_view;
mod worktree_command;
mod worktree_retire;

pub(crate) use fetch::{FetchJob, RemoteCheck};
pub use hosts::WorkspaceRemoteRoute;
pub(crate) use hosts::device_links;
pub(crate) use inbound::InboundLink;
pub(crate) use kit::{DeviceKitAnswer, DeviceKitCall, DeviceKitWork, KitJob, ProfilesRead};
pub(crate) use kit_store::{StoreAnswered, StoreJob};
pub use snapshot_delta::serialize_snapshot_delta;
pub use store_cli::StoreAskSnapshot;
#[cfg(test)]
pub(crate) use store_cli::StoreAskWhat;

use agent_areas::AgentLayoutPayload;
use agent_groups::AgentGroupPayload;
use agent_sleep::auto_switch::AutoSwitchSetPayload;
pub(crate) use agent_sleep::auto_switch::BeforeMove;
use agent_sleep::switch::AgentContinuePayload;
use agent_sleep::{AgentSleepSetPayload, AgentWakePayload, SleepingSessionPayload};
use control_lane::ControlLane;
pub(crate) use control_lane::LaneStart;
use events::*;
use operations::*;
pub(crate) use operations::{BesideRefusal, BesideTurn};
#[cfg(test)]
pub(crate) use terminal::NoTerminals;
use view_areas::{
    BrowserOpenPayload, BrowserStatePayload, ExternalForgottenPayload, ExternalGrantsPayload,
    ExternalOpenPayload, ViewLayoutPayload,
};
use workspace_view::{AreaIntent, WorkspaceViewPayload, WorkspaceViewStore};

use crate::agent_state::ReadRecordScope;
use crate::checkout_owner::{OwnerOpen, TabHost};
use crate::fork::{ForkRequest, fork_kind, fork_name, forkable, is_forkable};
use crate::handle::ChangeNotifier;
use crate::live::{
    LiveContext, PaneControlAction, PaneControlOutcome, PaneResizeDirection, PaneSplitDirection,
    RemoteControlAction, RemoteControlContext, RemoteControlOutcome, SessionFetchError,
};
use crate::model::{
    AgentStatusCode, ArchiveDetailSnapshot, CheckoutSnapshot, CoreOptions, DEFAULT_PANE_TEXT_SCALE,
    DiagnosticSnapshot, Edited, EditorDocumentSnapshot, EditorTabKind, EditorTabSnapshot,
    ExplorerOperationSnapshot, LastErrorSnapshot, LinkOrigin, OperatorFocusAck,
    PANE_TEXT_SCALE_STEP, PaneFindOpened, PaneFindRoute, PaneFindSnapshot,
    PaneFocusRequestSnapshot, PaneForkSnapshot, PaneLayoutNodeSnapshot, PaneLayoutSnapshot,
    PaneSnapshot, RemoteFileEntrySnapshot, RemoteFileListSnapshot, RemoteSessionSnapshot,
    RightPanelSection, SCHEMA_VERSION, SessionRowSnapshot, SidebarAgentSnapshot, Snapshot,
    StripTabKind, StripTabSnapshot, Surface, TabSnapshot, TerminalPaneSnapshot, UiStateSnapshot,
    WorkspaceSnapshot, clamp_pane_text_scale,
};
use crate::recent_closed::{
    ClosedAgent, ClosedContext, ClosedItem, ClosedPane, ClosedTabName, push_bounded,
};
use crate::remote::DeviceConnector;
use crate::sidebar::{SessionSnapshotPayload, project_agents};
use crate::{environment, files, live, persistence, session_sync, workspace};

fn conversation_agent_kind(kind: &str) -> bool {
    hide_session::Agent::from_kind(kind).is_some_and(|agent| agent.adapter().conversation.is_some())
}

/// Which engine workspace each tab belongs to, from each workspace's tab order.
pub(super) fn tab_owners(order: &BTreeMap<String, Vec<String>>) -> BTreeMap<String, String> {
    order
        .iter()
        .flat_map(|(workspace_id, tab_ids)| {
            tab_ids
                .iter()
                .map(move |tab_id| (tab_id.clone(), workspace_id.clone()))
        })
        .collect()
}

/// A device's engine workspaces' tab orders, keyed by the engine's own workspace id
/// and naming each tab by its device-scoped id, as the device's strips do.
/// The raw session carries one checkout per engine workspace, in the engine's order.
pub(super) fn device_workspace_tab_order(
    raw: &RemoteSessionSnapshot,
) -> BTreeMap<String, Vec<String>> {
    raw.workspaces
        .iter()
        .filter_map(|workspace| {
            let engine_id = workspace.session_workspace_ids.first()?;
            let tabs = workspace
                .checkouts
                .iter()
                .flat_map(|checkout| checkout.tabs.iter())
                .filter_map(|tab| tab.id.clone())
                .collect();
            Some((engine_id.clone(), tabs))
        })
        .collect()
}

/// Places one checkout's strip from its engine and editor tabs, settling a
/// held reorder once the engine reports the order it asked for.
///
/// A held reorder lands the moment the engine reports the order it asked for,
/// whichever path carried it: the move this reorder asked for, a move the
/// engine had already made, or a move another client made. A held reorder whose tabs are no longer
/// the checkout's tabs can never be reported, so it is dropped rather than
/// kept waiting for an order that cannot arrive.
fn place_checkout_strip(
    checkout: &mut CheckoutSnapshot,
    editor: Vec<StripTabSnapshot>,
    owners: &BTreeMap<String, String>,
    order: &mut BTreeMap<String, Vec<String>>,
    pending: &mut BTreeMap<String, PendingTabMove>,
    dropped_moves: &mut Vec<String>,
) {
    let engine_tabs = StripTabSnapshot::from_engine_tabs(&checkout.tabs);
    let stored = order.entry(checkout.id.clone()).or_default();
    if let Some(held) = pending.get(&checkout.id) {
        // Only the tabs the move was asked about: the workspace it named, as
        // this checkout currently holds them.
        let live_owned = engine_tabs
            .iter()
            .map(|entry| &entry.source_id)
            .filter(|tab_id| owners.get(*tab_id) == Some(&held.workspace_id))
            .cloned()
            .collect::<Vec<_>>();
        if live_owned.iter().cloned().collect::<BTreeSet<_>>()
            != held.engine_order.iter().cloned().collect::<BTreeSet<_>>()
        {
            pending.remove(&checkout.id);
            dropped_moves.push(checkout.id.clone());
        } else if live_owned == held.engine_order {
            *stored = held.desired.clone();
            pending.remove(&checkout.id);
        }
    }
    checkout.strip = ordered_strip(stored, &engine_tabs, &editor, owners);
    *stored = checkout
        .strip
        .iter()
        .map(|entry| entry.id.clone())
        .collect();
}

/// Places one checkout's tab strip.
///
/// The strip is a sequence of slots. A slot an entry already held it keeps, so
/// a file tab the operator dropped between two engine tabs stays where it was
/// put. The engine slots are then filled from the engine's own tab order, because
/// the engine owns where its tabs sit and a tab it moved has to move here too. A
/// tab that is new to the strip takes a slot at the end, which is where both a
/// newly opened file and a newly created engine tab belong.
fn ordered_strip(
    stored: &[String],
    engine_tabs: &[StripTabSnapshot],
    files: &[StripTabSnapshot],
    workspace_of: &BTreeMap<String, String>,
) -> Vec<StripTabSnapshot> {
    let mut by_id = BTreeMap::new();
    for entry in engine_tabs.iter().chain(files.iter()) {
        by_id.insert(entry.id.as_str(), entry.clone());
    }
    // A stored order that names the same tab twice holds one slot, not two, so
    // the engine slot count stays equal to the engine tab count below.
    let mut placed = Vec::with_capacity(engine_tabs.len() + files.len());
    let mut held = BTreeSet::new();
    for id in stored {
        let Some(entry) = by_id.get(id.as_str()) else {
            continue;
        };
        if held.insert(entry.id.clone()) {
            placed.push(entry.clone());
        }
    }
    placed.extend(
        engine_tabs
            .iter()
            .chain(files.iter())
            .filter(|entry| !held.contains(&entry.id))
            .cloned(),
    );
    // The engine orders its own workspace's tabs; it has no order that spans two of
    // them. So each engine slot is filled from the queue of the workspace that
    // slot already belongs to, which leaves Hide owning how the workspaces and
    // the file tabs interleave. Refilling from one flat queue is what undid
    // every drag in a checkout two engine workspaces share.
    let mut queues: BTreeMap<&str, VecDeque<&StripTabSnapshot>> = BTreeMap::new();
    let owner = |entry: &StripTabSnapshot| {
        workspace_of
            .get(&entry.source_id)
            .map_or("", |workspace_id| workspace_id.as_str())
    };
    for entry in engine_tabs {
        queues.entry(owner(entry)).or_default().push_back(entry);
    }
    for entry in &mut placed {
        if entry.kind == StripTabKind::Engine {
            *entry = queues
                .get_mut(owner(entry))
                .and_then(VecDeque::pop_front)
                .expect("every engine slot has an engine tab from its own workspace to fill it")
                .clone();
        }
    }
    placed
}

/// One reorder the operator asked for that the engine has not reported back yet.
#[derive(Clone, Debug, Eq, PartialEq)]
struct PendingTabMove {
    /// The whole strip order the entry was dropped into, as strip entry ids.
    desired: Vec<String>,
    /// The engine workspace the move was asked of. A checkout can hold tabs
    /// from several workspaces, and `tab.move` is indexed inside one of them,
    /// so this is the workspace whose reported order settles the move.
    workspace_id: String,
    /// The moved tab's own workspace's tabs in this checkout, in the order
    /// the operator asked for. That workspace reporting exactly this order is
    /// what commits the arrangement.
    engine_order: Vec<String>,
    target_id: String,
    generation: u64,
    connection_generation: u64,
    phase: String,
    stage: String,
    started_at_unix_ms: u64,
    deadline_at_unix_ms: Option<u64>,
    message: Option<String>,
    retryable: bool,
}

/// The engine that carries a tab move: this machine's, or the device whose
/// checkout the moved tab is in.
enum TabMoveCarrier {
    Local,
    Device(RemoteControlContext),
}

/// Translates a wanted engine tab order into the index `tab.move` takes.
///
/// The engine counts the insertion point in the list it still holds, before the
/// moved tab is taken out of it, so the index is the current position of
/// whichever tab is to end up behind the moved one.
///
/// `workspace_order` is the whole engine workspace's tab list, because that is
/// the list the engine indexes. `desired` is the order the operator asked for in
/// one checkout's strip, which is a subset of it: a workspace's tabs are split
/// across a repository and its worktrees whenever their panes are. Reading the
/// index off the subset instead lands the tab elsewhere as soon as the
/// checkout's tabs do not start at the workspace's first position.
///
/// A tab dropped at the end of its checkout's strip has no successor there, so
/// it goes in front of whichever workspace tab currently follows the checkout's
/// last tab, and at the end of the workspace when nothing follows.
///
/// `None` means the move cannot be expressed as an engine move: the named tab is
/// not one of the engine's, or an anchor it needs is not in the workspace's list.
fn engine_insert_index(
    workspace_order: &[String],
    desired: &[String],
    moved: &str,
) -> Option<usize> {
    let position = desired.iter().position(|tab_id| tab_id == moved)?;
    let index_of = |wanted: &str| workspace_order.iter().position(|tab_id| tab_id == wanted);
    if let Some(successor) = desired.get(position + 1) {
        return index_of(successor);
    }
    let Some(predecessor) = position
        .checked_sub(1)
        .and_then(|before| desired.get(before))
    else {
        // The checkout has one engine tab, so there is nothing to move it past.
        // Its own position is the index that leaves the workspace unchanged.
        return index_of(moved);
    };
    let after_predecessor = index_of(predecessor)? + 1;
    Some(
        workspace_order[after_predecessor..]
            .iter()
            .position(|tab_id| tab_id != moved)
            .map_or(workspace_order.len(), |offset| after_predecessor + offset),
    )
}

/// The folders that have to be open for a revealed path to have a row in the
/// tree: every ancestor between the checkout root and the path, and the path
/// itself when it is a folder.
///
/// The checkout root is left out because the outline always expands its own
/// root row; recording it would put a path in the persisted set that the view
/// never reads.
/// `path` with the `source` prefix replaced by `destination`, or `None`
/// when `path` is neither `source` nor inside it. Component-wise, so
/// `/repo/src2` is not inside `/repo/src`.
/// The checkout an explorer change was decided for: its tabs, its device's
/// expanded folders and its host are the ones the result applies to,
/// whatever is in front when the result lands.
#[derive(Clone, Debug)]
pub(crate) struct ExplorerTarget {
    pub(crate) workspace_id: String,
    pub(crate) checkout_id: String,
    pub(crate) device_id: String,
    pub(crate) root: String,
    /// Desk's Explorer asked: a created file opens on Desk's desk, not
    /// in a Workspace's View.
    pub(crate) desk: bool,
}

/// An Explorer change as the page asked for it. One asked while another runs
/// waits in `explorer_queue` and is planned when its turn comes, against the
/// checkout in front then; changes run one at a time in the order they were
/// asked, so one that relies on the change before it (a rename, then a move
/// of the renamed item) reaches the host after that change landed.
#[derive(Clone, Debug)]
pub(crate) struct ExplorerRequest {
    pub(crate) root: String,
    pub(crate) device: Option<String>,
    /// Desk's Explorer asked: the change is planned against the registered
    /// checkout at `root` on `device`, which Desk's session shows, rather
    /// than the checkout in front (PRD desk-2-ui B35).
    pub(crate) desk: bool,
    pub(crate) change: ExplorerChange,
}

#[derive(Clone, Debug)]
pub(crate) enum ExplorerChange {
    Create {
        kind: files::ExplorerOperationKind,
        parent: String,
        name: String,
    },
    Rename {
        path: String,
        name: String,
    },
    Move {
        path: String,
        destination: String,
    },
    /// `path` copied into the folder `destination`.
    Copy {
        path: String,
        destination: String,
    },
    /// A drop's items written into the folder `destination`.
    Import {
        destination: String,
        items: Vec<files::ImportItem>,
    },
    Trash {
        path: String,
        select_after: String,
        inode: Option<u64>,
    },
}

impl ExplorerChange {
    fn kind(&self) -> files::ExplorerOperationKind {
        match self {
            Self::Create { kind, .. } => *kind,
            Self::Rename { .. } => files::ExplorerOperationKind::PathRename,
            Self::Move { .. } => files::ExplorerOperationKind::PathMove,
            Self::Copy { .. } => files::ExplorerOperationKind::PathCopy,
            Self::Import { .. } => files::ExplorerOperationKind::PathImport,
            Self::Trash { .. } => files::ExplorerOperationKind::PathTrash,
        }
    }

    /// The row the change started from, where a refusal is shown: the folder
    /// a copy or a drop was meant to land in, since that is where the
    /// operator pasted or dropped.
    fn started_from(&self) -> &str {
        match self {
            Self::Create { parent, .. } => parent,
            Self::Copy { destination, .. } | Self::Import { destination, .. } => destination,
            Self::Rename { path, .. } | Self::Move { path, .. } | Self::Trash { path, .. } => path,
        }
    }

    fn plan(&self, root: &str) -> Result<files::ExplorerOperation, files::ExplorerFailure> {
        match self {
            Self::Create { kind, parent, name } => {
                files::ExplorerOperation::create(*kind, root, parent, name)
            }
            Self::Rename { path, name } => files::ExplorerOperation::rename(root, path, name),
            Self::Move { path, destination } => {
                files::ExplorerOperation::move_into(root, path, destination)
            }
            Self::Copy { path, destination } => {
                files::ExplorerOperation::copy_into(root, path, destination)
            }
            Self::Import { destination, items } => {
                files::ExplorerOperation::import_into(root, destination, items.clone())
            }
            Self::Trash {
                path,
                select_after,
                inode,
            } => files::ExplorerOperation::trash(root, path, select_after, *inode),
        }
    }
}

/// A change waiting behind the running one, with the checkout that was in
/// front when it was asked: it runs only if that checkout is still in front
/// when its turn comes.
#[derive(Debug)]
struct WaitingExplorerChange {
    owner: Option<(String, String)>,
    request: ExplorerRequest,
}

/// How many Explorer changes wait behind the running one. A drag and the
/// keys that follow it queue one or two; past this the newest is refused.
const EXPLORER_QUEUE_LIMIT: usize = 4;

fn retarget_path(path: &str, source: &str, destination: &str) -> Option<String> {
    if path == source {
        return Some(destination.to_owned());
    }
    let rest = path.strip_prefix(source)?.strip_prefix('/')?;
    Some(format!("{destination}/{rest}"))
}

/// The folders from `checkout_path` down to `path`, both wire spellings of
/// one device's paths, and `path` itself when it is a folder.
fn reveal_expansion_paths(checkout_path: &str, path: &str, is_directory: bool) -> Vec<String> {
    let Ok(relative) = hide_platform::path::wire_relative(checkout_path, path) else {
        return Vec::new();
    };
    let mut expanded = Vec::new();
    let mut current = hide_platform::path::RelPath::root();
    let mut names = relative.names().peekable();
    while let Some(name) = names.next() {
        if names.peek().is_none() && !is_directory {
            break;
        }
        current = current.join(name).expect("a name of a parsed path");
        expanded.push(hide_platform::path::wire_join(checkout_path, &current));
    }
    expanded
}

/// The absolute lifetime of one stage of an engine-owned mutation: restore
/// capture, the request itself, and the topology wait each get this long
/// before the operation becomes a caller-visible unknown result (PRD D-08).
const CLOSE_STAGE_TIMEOUT_MS: u64 = 5_000;

/// How long a view-state notification may stay unconfirmed before Hide stops
/// treating the engine's answer as pending.
///
/// The round trip measured on this machine is roughly 130 ms for the request
/// and 170 ms more for the confirming event, so three seconds never trips on
/// a healthy engine while still releasing a value quickly when the engine has
/// stopped answering. The value is kept when the wait expires; only the
/// waiting stops.
const VIEW_FOCUS_NOTIFICATION_TIMEOUT_MS: u64 = 3_000;

// How many sent, unanswered tab moves Hide remembers at once, the same
// number of the engine's moves the engine keeps. Each lives at most
// `VIEW_FOCUS_NOTIFICATION_TIMEOUT_MS`; a burst of tab switches faster than
// that evicts the oldest and reports it.
use crate::sidebar::TAB_FOCUS_LIMIT;

/// A pane focus Hide has already made and told the engine about.
///
/// Hide owns the focused pane, so the value in the snapshot is not a
/// prediction to be undone. This records only that a notification is in
/// flight, which is what tells an engine layout naming an older pane apart
/// from an operator focusing something outside Hide. The tab moves a pane
/// focus makes are kept with the tab focuses (`tab_focus.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingViewFocus {
    /// The pane id Hide asked the engine to focus.
    target_id: String,
    /// Present only for an explicit relationship Open/Return request. The
    /// core owns the outcome; the shell supplies this opaque correlation id
    /// only so it can consume the answer to the action it initiated.
    request_id: Option<String>,
    /// Local pane controls settle by operation identity, never by target alone.
    pane_control_serial: Option<u64>,
    /// Whether the request has left for the engine. A request still waiting its
    /// turn on the control lane cannot be answered yet, and its wait does
    /// not run out.
    sent: bool,
    requested_at_unix_ms: u64,
}

impl PendingViewFocus {
    fn new(target_id: impl Into<String>) -> Self {
        Self {
            target_id: target_id.into(),
            request_id: None,
            pane_control_serial: None,
            sent: false,
            requested_at_unix_ms: unix_milliseconds(),
        }
    }

    fn pane_request(target_id: impl Into<String>, request_id: String) -> Self {
        Self {
            target_id: target_id.into(),
            request_id: Some(request_id),
            pane_control_serial: None,
            sent: false,
            requested_at_unix_ms: unix_milliseconds(),
        }
    }

    fn expired_at(&self, now_unix_ms: u64) -> bool {
        self.sent
            && now_unix_ms.saturating_sub(self.requested_at_unix_ms)
                >= VIEW_FOCUS_NOTIFICATION_TIMEOUT_MS
    }
}

/// One socket operation in the pane-focus chain. The latest intent lives in
/// `pending_pane_focus`; replacing it cannot start a second socket operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingPaneFocusControl {
    pub(crate) serial: u64,
    pub(crate) target_id: String,
    pub(crate) live_generation: u64,
}

/// How many diagnostics the snapshot keeps. Newest are kept; the oldest go.
const DIAGNOSTIC_RETENTION: usize = 256;
/// Pages whose last operator focus number the snapshot keeps, oldest evicted.
const OPERATOR_FOCUS_CLIENT_LIMIT: usize = 16;
/// Longest client id a page may give its operator focus events.
const OPERATOR_FOCUS_CLIENT_ID_LIMIT: usize = 64;

/// How many tabs keep their panes attached: the one on screen and the four
/// most recently shown.
///
/// Five is the operator's working set, not a memory bound. Time-based expiry
/// was rejected because the core owns no timer and the behaviour could not be
/// proved without one; a visit count is decided by the same events that draw
/// the screen.
pub(crate) const ATTACHED_TAB_LIMIT: usize = 5;

/// How long a relocation waits before Hide asks again.
///
/// A failed move is retried on the next ingest that finds the child still
/// split, and a delegated child changes state often enough that one arrives.
/// The window keeps a persistently refusing engine from being asked once per
/// event without adding a timer of its own (PRD B36).
/// A move the engine acknowledged holds its stamp too, until the published layout
/// shows the child in its own tab; its events arrive after the answer.
const RELOCATION_RETRY_INTERVAL_MS: u64 = 5_000;

/// A pane move Hide asked of the engine on its own: when it asked, which is
/// the pane's own retry interval, and for a bot thread's session the two tabs
/// its join holds.
#[derive(Clone, Debug)]
pub(crate) struct Relocation {
    asked_at: u64,
    join: Option<JoinHold>,
}

/// A join into a bot thread's tab holds the tab it leaves and the tab it
/// enters as one geometry operation of each (`geometry_in_flight`), from the
/// ask until a layout shows where the pane is: in `into` it is placed, and
/// anywhere else, read after the answer, the tabs are let go and the session
/// waits out its retry interval. A refusal lets them go at once.
#[derive(Clone, Debug)]
pub(crate) struct JoinHold {
    into: String,
    from: String,
    wait: JoinWait,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum JoinWait {
    /// Its worker runs.
    Moving,
    /// The engine answered that it moved the pane, or its answer was lost,
    /// at this instant, and a topology read was asked for: a layout read
    /// before it can show the pane where it was.
    Answered(std::time::Instant),
    /// A topology read begun after the answer: the layout that pass brings
    /// says where the pane is.
    Read,
}

/// What the engine says about its tabs, kept per engine workspace.
///
/// A checkout is keyed by path, so several engine workspaces can share one
/// checkout, and each of them names an active tab. Only the focused
/// workspace's active tab is a tab the engine has focused; the others are each
/// workspace's memory of where it was last, and following one of those moved
/// the canvas away from the tab the operator had just chosen.
#[derive(Clone, Debug, Default, PartialEq)]
struct EngineTabView {
    /// The engine's active tab in each engine workspace.
    active_tab_by_workspace: BTreeMap<String, String>,
    /// The engine workspace that owns each tab.
    workspace_by_tab: BTreeMap<String, String>,
    /// The active tab of the engine's focused workspace.
    focused_tab_id: Option<String>,
    focus_event: Option<crate::sidebar::SessionTabFocus>,
}

impl EngineTabView {
    fn from_payload(payload: &SessionSnapshotPayload) -> Self {
        let active_tab_by_workspace = payload
            .workspaces
            .iter()
            .filter_map(|workspace| {
                let active_tab_id = workspace.active_tab_id.as_deref()?.trim();
                (!active_tab_id.is_empty())
                    .then(|| (workspace.workspace_id.clone(), active_tab_id.to_owned()))
            })
            .collect::<BTreeMap<_, _>>();
        let mut workspace_by_tab = payload
            .tabs
            .iter()
            .filter(|tab| !tab.workspace_id.trim().is_empty())
            .map(|tab| (tab.tab_id.clone(), tab.workspace_id.clone()))
            .collect::<BTreeMap<_, _>>();
        for layout in &payload.layouts {
            workspace_by_tab
                .entry(layout.tab_id.clone())
                .or_insert_with(|| layout.workspace_id.clone());
        }
        // The focused pane's workspace stands in when the session names no
        // focused workspace, which is the shape older payloads and the test
        // fixtures have.
        let focused_workspace_id = payload
            .focused_workspace_id
            .as_deref()
            .map(str::trim)
            .filter(|workspace_id| !workspace_id.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                let focused_pane_id = payload.focused_pane_id.as_deref()?;
                payload
                    .layouts
                    .iter()
                    .find(|layout| {
                        layout
                            .panes
                            .iter()
                            .any(|pane| pane.pane_id == focused_pane_id)
                    })
                    .map(|layout| layout.workspace_id.clone())
            });
        let focused_tab_id = focused_workspace_id
            .as_deref()
            .and_then(|workspace_id| active_tab_by_workspace.get(workspace_id))
            .cloned();
        Self {
            focus_event: payload.tab_focus.clone().filter(|event| {
                focused_tab_id.as_ref() == Some(&event.tab_id)
                    && focused_workspace_id.as_ref() == Some(&event.workspace_id)
            }),
            active_tab_by_workspace,
            workspace_by_tab,
            focused_tab_id,
        }
    }

    /// Whether the engine shows this tab in the workspace that owns it. That is
    /// what confirms a tab focus Hide asked for: which workspace the engine's
    /// keyboard is in does not decide it. Older snapshots omit the active
    /// tab for a workspace that has only one tab; that shape is unambiguous.
    /// A multi-tab workspace without an active-tab verdict stays unknown so
    /// an old focused layout cannot acknowledge a new pane-focus request.
    fn is_active_in_its_workspace(&self, tab_id: &str) -> bool {
        let Some(workspace_id) = self.workspace_by_tab.get(tab_id) else {
            return false;
        };
        match self.active_tab_by_workspace.get(workspace_id) {
            Some(active_tab_id) => active_tab_id == tab_id,
            None => {
                self.workspace_by_tab
                    .values()
                    .filter(|candidate| *candidate == workspace_id)
                    .count()
                    == 1
            }
        }
    }

    fn active_tab_ids(&self) -> BTreeSet<String> {
        self.workspace_by_tab
            .keys()
            .filter(|tab_id| self.is_active_in_its_workspace(tab_id))
            .cloned()
            .collect()
    }
}

/// Which of the two view-state values a pending notification is about.
///
/// The tab and the pane run the same four paths - confirm, follow, refuse,
/// time out - and differ only in the words their records use. Naming those
/// words once is what keeps the paths from drifting apart: the refusal and
/// the timeout had already grown two different reporting shapes for the same
/// event before this existed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewFocusSlot {
    Tab,
    Pane,
}

impl ViewFocusSlot {
    fn what(self) -> &'static str {
        match self {
            Self::Tab => "tab",
            Self::Pane => "pane",
        }
    }

    fn id_key(self) -> &'static str {
        match self {
            Self::Tab => "tab_id",
            Self::Pane => "pane_id",
        }
    }

    fn refused_kind(self) -> &'static str {
        match self {
            Self::Tab => "tab.focus.refused",
            Self::Pane => "pane.focus.refused",
        }
    }

    /// What Hide does with the value it kept, said the way the operator would
    /// describe it: a tab is on screen, a pane has the keyboard.
    fn kept_phrase(self) -> &'static str {
        match self {
            Self::Tab => "Hide keeps showing it",
            Self::Pane => "Hide keeps it focused",
        }
    }
}

/// Copies each pane's status word and close-confirmation answer from the agent
/// rows that carry the read axis.
///
/// A pane tree is projected separately from the agent rows, by a pass that
/// cannot see the read record ledger and does not know which pane is focused.
/// Left alone it publishes `Done` and demands a close confirmation for every
/// pane the operator has already read. One owner decides the answer; every
/// tree copies it, local and remote alike, because a pane is a pane.
fn sync_pane_status(
    workspaces: &mut [WorkspaceSnapshot],
    agents: &[SidebarAgentSnapshot],
    focused: Option<&str>,
    machine: crate::agent_sleep::SleepMachine,
) -> bool {
    let by_pane = agents
        .iter()
        .map(|agent| {
            (
                agent.pane_id.as_str(),
                (
                    agent.status_code,
                    agent.requires_close_confirmation,
                    agent.requires_close_status_check,
                ),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let mut changed = false;
    for pane in workspaces
        .iter_mut()
        .flat_map(|workspace| workspace.checkouts.iter_mut())
        .flat_map(|checkout| checkout.tabs.iter_mut())
        .flat_map(|tab| tab.panes.iter_mut())
    {
        let Some((status_code, requires_close_confirmation, requires_close_status_check)) =
            by_pane.get(pane.id.as_str()).copied()
        else {
            continue;
        };
        if pane.status_code != status_code {
            pane.status_code = status_code;
            changed = true;
        }
        if pane.requires_close_confirmation != requires_close_confirmation {
            pane.requires_close_confirmation = requires_close_confirmation;
            changed = true;
        }
        if pane.requires_close_status_check != requires_close_status_check {
            pane.requires_close_status_check = requires_close_status_check;
            changed = true;
        }
    }
    // The tab uses the very row whose read, lineage and sleep axes were just
    // derived. A second status derivation here would diverge from the sidebar.
    let agent_by_pane = agents
        .iter()
        .map(|agent| (agent.pane_id.as_str(), agent))
        .collect::<BTreeMap<_, _>>();
    for tab in workspaces
        .iter_mut()
        .flat_map(|workspace| &mut workspace.checkouts)
        .flat_map(|checkout| &mut checkout.tabs)
    {
        if let Some(focused) = focused.filter(|id| tab.panes.iter().any(|pane| pane.id == *id)) {
            changed |= tab.naming.focused_pane_id != focused;
            tab.naming.focused_pane_id = focused.to_owned();
        }
        let agent = agent_by_pane
            .get(tab.naming.focused_pane_id.as_str())
            .copied();
        if !tab.naming.focused_pane_id.is_empty() {
            tab.naming.automatic = crate::model::display_tab_label(
                "",
                tab.naming.number,
                agent.map(|agent| agent.identity_label.as_str()),
                tab.naming
                    .processes
                    .get(&tab.naming.focused_pane_id)
                    .map(String::as_str),
            );
            let label = crate::model::display_tab_label(
                &tab.naming.raw,
                tab.naming.number,
                Some(&tab.naming.automatic),
                None,
            );
            changed |= tab.label.as_deref() != Some(&label);
            tab.label = Some(label);
        }
        let representative = agent.map(crate::model::TabAgentSnapshot::from);
        if tab.agent != representative {
            tab.agent = representative;
            changed = true;
        }
    }
    for checkout in workspaces
        .iter_mut()
        .flat_map(|workspace| &mut workspace.checkouts)
    {
        rename::refresh_strip_labels(checkout);
    }
    // What the pane body and its menu say about sleep follows the same row,
    // and a pane whose agent left takes neither with it.
    let sleep_by_pane = agents
        .iter()
        .map(|agent| {
            (
                agent.pane_id.as_str(),
                (
                    agent.sleep.clone(),
                    crate::agent_sleep::sleep_action(agent, machine),
                ),
            )
        })
        .collect::<BTreeMap<_, _>>();
    for pane in workspaces
        .iter_mut()
        .flat_map(|workspace| workspace.checkouts.iter_mut())
        .flat_map(|checkout| checkout.tabs.iter_mut())
        .flat_map(|tab| tab.panes.iter_mut())
    {
        let (sleep, sleep_action) = sleep_by_pane
            .get(pane.id.as_str())
            .cloned()
            .unwrap_or((None, None));
        if pane.sleep != sleep {
            pane.sleep = sleep;
            changed = true;
        }
        if pane.sleep_action != sleep_action {
            pane.sleep_action = sleep_action;
            changed = true;
        }
    }
    changed |= crate::agent_state::sync_checkout_agent_summaries(workspaces, agents);
    changed |= sync_strip_agent_identity(workspaces, agents);
    changed |= crate::project_context::sort_projects(workspaces, agents);
    changed
}

/// Titles each engine strip entry after the one agent its tab holds.
///
/// Runs on the same passes as the pane status, so the entry's mark and
/// emphasis follow the read axis, and again whenever a strip is rebuilt, so
/// a fresh entry never reaches the shell without its identity (PRD D-16).
fn sync_strip_agent_identity(
    workspaces: &mut [WorkspaceSnapshot],
    agents: &[SidebarAgentSnapshot],
) -> bool {
    let mut changed = false;
    for checkout in workspaces
        .iter_mut()
        .flat_map(|workspace| workspace.checkouts.iter_mut())
    {
        for entry in checkout
            .strip
            .iter_mut()
            .filter(|entry| entry.kind == crate::model::StripTabKind::Engine)
        {
            let identity = checkout
                .tabs
                .iter()
                .find(|tab| tab.id.as_deref() == Some(entry.source_id.as_str()))
                .and_then(|tab| {
                    let mut held = agents
                        .iter()
                        .filter(|agent| tab.panes.iter().any(|pane| pane.id == agent.pane_id));
                    let first = held.next()?;
                    held.next()
                        .is_none()
                        .then(|| crate::sidebar::agent_chip(first))
                });
            if entry.agent_identity != identity {
                entry.agent_identity = identity;
                changed = true;
            }
        }
    }
    changed
}

/// Drops the text scale of a pane the server no longer reports, on the same
/// pass that drops its read record, so neither map grows forever. Returns
/// whether anything was dropped.
///
/// It runs on every pass that carries a fresh agent list rather than only when
/// a read record moved: an operator who has looked at nothing moves no record,
/// and gating on that left dead panes' zoom in the store forever.
///
/// A pass only drops keys in the namespace it owns, for the same reason read
/// record eviction does: a local sync holds no remote pane list, so unscoped it
/// deleted every remote pane's zoom the moment any local agent changed state.
fn prune_pane_text_scales(
    scales: &mut BTreeMap<String, f32>,
    workspaces: &[WorkspaceSnapshot],
    agents: &[SidebarAgentSnapshot],
    scope: ReadRecordScope<'_>,
) -> bool {
    let live = workspaces
        .iter()
        .flat_map(|workspace| workspace.checkouts.iter())
        .flat_map(|checkout| checkout.tabs.iter())
        .flat_map(|tab| tab.panes.iter())
        .map(|pane| pane.id.as_str())
        .chain(agents.iter().map(|agent| agent.pane_id.as_str()))
        .collect::<HashSet<_>>();
    let before = scales.len();
    scales.retain(|pane_id, _| !scope.owns(pane_id) || live.contains(pane_id.as_str()));
    scales.len() != before
}

/// Every pane the remote topology holds, independent of agent detection or focus.
fn remote_live_pane_ids(session: &RemoteSessionSnapshot) -> HashSet<String> {
    session
        .workspaces
        .iter()
        .flat_map(|workspace| workspace.checkouts.iter())
        .flat_map(|checkout| checkout.tabs.iter())
        .flat_map(|tab| tab.panes.iter())
        .map(|pane| pane.id.clone())
        .collect()
}

/// Every pane `session` lists, and the panes on screen: while its machine
/// is in front, exactly the tabs its selected group shows. Without a core
/// layout, the legacy engine-focused tab supplies the initial canvas.
fn remote_terminal_pane_sets(
    session: &RemoteSessionSnapshot,
    target_is_active: bool,
    shown_tabs: Option<&[String]>,
) -> (HashSet<String>, HashSet<String>) {
    let live_pane_ids = remote_live_pane_ids(session);
    if !target_is_active {
        return (live_pane_ids, HashSet::new());
    }
    let active_tab_id = session.focused_tab_id.as_deref().or_else(|| {
        session
            .focused_checkout_id
            .as_deref()
            .and_then(|checkout_id| session.active_tab_ids.get(checkout_id))
            .map(String::as_str)
    });
    let active_pane_ids = session
        .workspaces
        .iter()
        .flat_map(|workspace| workspace.checkouts.iter())
        .flat_map(|checkout| checkout.tabs.iter())
        .filter(|tab| {
            tab.id.as_deref().is_some_and(|id| {
                shown_tabs.map_or(Some(id) == active_tab_id, |shown| {
                    shown.iter().any(|tab| tab == id)
                })
            })
        })
        .flat_map(|tab| tab.panes.iter())
        .map(|pane| pane.id.clone())
        .collect();
    (live_pane_ids, active_pane_ids)
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
enum RemoteTabCreationIdentity {
    Label(String),
    Admission(u64),
}

fn remote_tab_creation_key(
    target_id: &str,
    action: &RemoteControlAction,
) -> Option<(String, String, String, RemoteTabCreationIdentity)> {
    match action {
        RemoteControlAction::CreateTab {
            workspace_id,
            cwd,
            label,
            admission_id,
            ..
        } => Some((
            target_id.to_owned(),
            workspace_id.clone(),
            cwd.clone(),
            admission_id.map_or_else(
                || RemoteTabCreationIdentity::Label(label.clone()),
                RemoteTabCreationIdentity::Admission,
            ),
        )),
        // An owner being opened is keyed by its folder.
        RemoteControlAction::OpenOwner {
            owner,
            cwd,
            label,
            admission_id,
            ..
        } => Some((
            target_id.to_owned(),
            owner.path().to_owned(),
            cwd.clone(),
            admission_id.map_or_else(
                || RemoteTabCreationIdentity::Label(label.clone()),
                RemoteTabCreationIdentity::Admission,
            ),
        )),
        _ => None,
    }
}

/// A file tab that has been read but not yet put on screen.

#[derive(Clone, Debug, Eq, PartialEq)]
struct PurposeOperationTarget {
    id: u64,
    checkout_id: String,
    remote_target_id: Option<String>,
}

/// The first prompt and CLI arguments of the agent one task starts.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct TaskAgentLaunch {
    pub(crate) task: u64,
    pub(crate) prompt: Option<String>,
    pub(crate) args: Vec<String>,
    /// The model and effort among `args`, which the started pane keeps for
    /// the agent's restarts.
    pub(crate) launch: hide_agent_adapter::LaunchChoice,
    /// The profile the agent runs with (`crate::launch::Request::profile`),
    /// `None` for the built-in default.
    pub(crate) profile: Option<(hide_agent_adapter::ProfileId, String)>,
    pub(crate) resume_reference: Option<crate::sidebar::SessionAgentSessionPayload>,
    /// The session a resume that names no account (a session line or
    /// record) names by its file or id: the worker asks the session's
    /// machine which account holds it and gives `profile` that account's
    /// profile before anything starts (PRD agent-profiles B19,
    /// `Runtime::settle_session_profile`).
    pub(crate) profile_from_session: Option<crate::sidebar::SessionAgentSessionPayload>,
}

/// One repository of a node's GitHub read: the generation it was last asked
/// with, when, and the linked issues that ask named, so a new link asks again
/// at once rather than at the next re-read.
#[derive(Clone, Debug)]
pub(crate) struct DeviceGithubRead {
    generation: u64,
    asked_at: std::time::Instant,
    links: Vec<crate::issues::IssueReference>,
    /// The last answer's own outcome, taken before a failed part was filled
    /// in from the answer before it (`keep_previous_reads`), as this
    /// machine's clock takes it (`github_answered`).
    answered: Option<crate::model::GithubReadOutcome>,
}

/// Whether `actor` is one of Hide's own roles that writes notices rather
/// than hands work: what it writes is its recipient's status now, never a
/// letter (PRD letters-missions-simplify D-03, D-16), so a letter of one an
/// earlier build kept waiting ends `expired` (`Ledger::address_letters`).
/// Desk, Memory and automations hand work, and their letters stay letters.
pub(crate) fn hide_notice(actor: &crate::delivery::Actor) -> bool {
    actor.hide_itself()
        && [
            held_letters::DELIVERY_ROLE,
            agent_sleep::letters::WAKE_ROLE,
            blocked_children::BLOCKED_ROLE,
            // The role an earlier build told agents of an engine switch
            // under, which the heal's line replaced (`heal_letters`).
            "transition",
            crate::delivery::typed::INPUT_ROLE,
            missions::CONDUCTOR_ROLE,
        ]
        .into_iter()
        .any(|role| actor.pane_id.strip_prefix(crate::delivery::HIDE_PREFIX) == Some(role))
}

/// Work that waits for the state as it is now to be on disk, told whether it
/// is (`Runtime::after_saved`).
type AfterStateSave = Box<dyn FnOnce(&mut Runtime, bool) + Send>;

pub struct Runtime {
    snapshot: Snapshot,
    delivery_ledger: Result<Arc<crate::delivery::ledger::Ledger>, String>,
    /// Each pane's letters and started agents in time order, built from the
    /// published ledger off the lock (`delivery::correspondence`), which the
    /// turn card's letters are read from; empty while the ledger is
    /// unavailable.
    letter_index: Arc<crate::delivery::correspondence::Correspondence>,
    /// What the ledger says Hide itself started, derived again only when a
    /// ledger change moves it (PRD hide-ai-origin-mark D-01).
    hide_started: crate::coordination::started::HideStarted,
    delivery_client: Option<crate::delivery::worker::Client>,
    delivery_observations: HashMap<String, delivery::Observation>,
    /// Declarations whose Done is being written on a settle thread, so a
    /// repeat press starts no second thread (PRD ask-human B18).
    human_turns_settling: Arc<Mutex<std::collections::HashSet<String>>>,
    /// Each standing person's turn by the pane its agent runs in, as the
    /// ledger last read says, which every row pass lays on its row
    /// (`human_turn.rs`). A ledger that could not be read leaves it as it was.
    human_turns_laid: HashMap<String, crate::model::DeclaredHumanTurn>,
    /// The person's turns the ledger holds, by pane; `human_turns_laid` adds
    /// the store's confirms to them (`store_cli`).
    human_turns_declared: HashMap<String, crate::model::DeclaredHumanTurn>,
    /// Counts `observe_delivery` passes; fences each observation's laid turn.
    delivery_observe_generation: u64,
    /// View openers waiting for their document, Sends under way, and the
    /// feedback worker (PRD view-opener-feedback).
    view_feedback: view_feedback::FeedbackRuntime,
    /// Which session each Files strip was settled for (`view_sessions.rs`).
    view_sessions: view_sessions::ViewSessions,
    /// The panes held as an unsent draft, kept across a restart so a daemon
    /// that starts over does not type a bell over what the operator typed
    /// (`composer_store.rs`); absent in a runtime with no state folder.
    composer_marks: Vec<crate::composer_store::Mark>,
    /// When each observed pane's input was last traced (`delivery.input`).
    delivery_input_traced: HashMap<String, u64>,
    composer_store: Option<crate::composer_store::ComposerStore>,
    /// Each Conductor's mission and the store that keeps them
    /// (`missions.rs`, PRD software-factory-conductor D-22).
    missions: missions::MissionRuntime,
    plans: plans::PlanRuntime,
    /// The names people gave sessions in Hide, for the rows drawn
    /// (`runtime/session_names.rs`).
    session_names: crate::session_names::SessionNames,
    /// The agent versions whose composer was checked against its
    /// declaration (`composer_checks.rs`), and the store that keeps them.
    composer_checks: Vec<crate::composer_checks::Check>,
    composer_checks_store: Option<crate::composer_checks::ComposerChecks>,
    delivery_overflow: HashSet<String>,
    delivery_connected: HashSet<String>,
    /// Each host's engine panes as the session sync last published them.
    delivery_panes: HashMap<String, crate::coordination::PaneRead>,
    /// Live registrations whose panes the engine no longer has, for the delivery
    /// store to end; an entry leaves once the published ledger shows it
    /// ended.
    registrations_gone: std::collections::BTreeMap<String, crate::coordination::PaneGone>,
    /// The panes of the live registrations, as the ledger last read holds
    /// them: what a pane read's shells alone are narrowed to, so a shell no
    /// registration names moves nothing (`observe_registration_panes`).
    registered_panes: delivery::RegisteredPanes,
    /// Registrations a sleeping session's wake continues, for the delivery
    /// store to point at the woken pane; an entry leaves once the published
    /// ledger shows the registration moved.
    registration_rebinds: std::collections::BTreeMap<String, crate::coordination::Rebind>,
    /// The registrations whose pane runs another agent's conversation now,
    /// with that agent's registration, which the delivery store hands them
    /// over to (`Runtime::observe_successions`, `coordination::succeed`).
    registration_successions: std::collections::BTreeMap<String, crate::coordination::Succession>,
    /// Unregistered pane agents whose confirmed session Hide observed, for the
    /// delivery store's upkeep to register once as unnamed operator roots
    /// (`Runtime::observe_unregistered_agents`, `coordination::register_observed`).
    observed_registrations: std::collections::BTreeMap<String, crate::coordination::AgentRecord>,
    /// True when the last `observe_unregistered_agents` pass skipped an
    /// observed session-bearing pane for a transient reason (in-flight hold,
    /// fork, running spawn, wait, or missing machine id/scope), so the next
    /// `observe_delivery` retries even if the payload identities did not move.
    observed_registrations_deferred: bool,
    /// Archive deletes whose record lines the link worker is removing.
    archive_deletes_sent: HashSet<crate::session_archive::ArchiveId>,
    /// What the session archive last handed the link worker.
    archive_retention_sent: Arc<crate::links::store::ArchiveFacts>,
    /// What the link record keeps of sessions, from its project summaries:
    /// who started whom and the pull requests each made, so a row's list
    /// gathers its ended descendants' (`agent_state::work::family`). Made
    /// again only when a summary changes.
    recorded_pulls: crate::agent_state::work::family::Recorded,
    /// The panes whose pull request list is past its cap, so the crossing
    /// is logged once (`lay_session_pulls`).
    pulls_over_cap: HashSet<String>,
    /// When each resumed archived member's registration began waiting for
    /// the delivery store to see its new pane, by agent id.
    archive_registration_waits: HashMap<String, u64>,
    /// The machine this core runs on. Device labels are mutable
    /// presentation, while lineage and every key naming this machine use
    /// this operating-system id.
    node: crate::node::NodeId,
    /// What this machine calls itself (`CoreOptions::machine_name`), on its
    /// device row.
    machine_name: Option<String>,
    /// Where this machine shows its Windows PC's drives
    /// (`CoreOptions::windows_drives`), on its device row.
    windows_drives: Option<String>,
    device_machine_ids: HashMap<String, String>,
    /// Devices renamed to their machine ids whose core state is not saved
    /// yet, each with the naming round that renamed it; each connects once a
    /// save that took the state at or after that round holds it
    /// (`device_names`).
    device_names_saving: BTreeMap<String, u64>,
    /// The last naming round: it only ever grows, so a save taken before a
    /// device was renamed again never stands for the new name.
    device_naming_round: u64,
    /// Legacy devices whose consent took their machine id on this run: the
    /// next start names them (`device_names`).
    device_machine_bound: HashSet<String>,
    unresolved_machine_lineage: HashSet<String>,
    file_roots: Option<crate::files::FileRoots>,
    state_path: PathBuf,
    pending_session_resolutions: BTreeMap<String, crate::agent_state::sessions::Resolution>,
    failed_session_resolutions: BTreeMap<String, crate::agent_state::sessions::Resolution>,
    /// 다시 볼 것 changes waiting on their save; `None` removes the mark.
    pending_revisit: BTreeMap<String, Option<crate::agent_state::sessions::RevisitMark>>,
    /// What the doorbell's last pass holds: each letter's reason, and each
    /// status ring's with since when (`held::Holds`).
    delivery_holds: crate::delivery::held::Holds,
    /// The panes whose letters and notices the operator is shown waiting on
    /// a possible draft or an input no read finds, with how many and why
    /// (`doorbell::letters_waiting`).
    letters_waiting: BTreeMap<String, crate::delivery::held::Waiting>,
    /// When the session projection is next due on the clock: the oldest
    /// Resolved row leaves the 24-hour window, or a blocked child's grace ends.
    session_window_deadline_unix_ms: u64,
    #[cfg(test)]
    pane_header_derivations: usize,
    state_save_pending: bool,
    state_save_active: bool,
    state_save_worker: Option<crate::recover::Resident>,
    /// What runs once the next save of the state answers (`after_saved`).
    after_state_save: Vec<AfterStateSave>,
    project_settings_pending: BTreeMap<String, project_settings::Pending>,
    guardrails: guardrails::GuardrailsWork,
    /// This machine's primary language as an interface language, read once
    /// at launch (`output_language`); `None` when it names none Hide has.
    system_language: Option<crate::model::InterfaceLanguage>,
    /// Where the SSH config that names each registered device's host lives;
    /// `None` when the process has no usable HOME, which every connect then
    /// reports rather than guessing a path.
    home_path: Option<PathBuf>,
    /// Codex's folder as Codex reads it, from the environment report
    /// (`hide_agent_adapter::AgentAdapter::home`, read scope): where the
    /// operator's own Codex instructions are. `None` without a home or with a
    /// `CODEX_HOME` Hide cannot place.
    codex_home: Option<PathBuf>,
    /// The SSH client and coordinator of each registered device that is
    /// connected or connecting, keyed by device id. Removing a device drops
    /// its entry; the coordinator handle moves to `retired_remote_syncs`.
    remote_connections: HashMap<String, devices::RemoteDeviceConnection>,
    /// The link each node that dialed this core brought, until its
    /// connection takes it (`inbound`).
    inbound_arrivals: HashMap<String, crate::remote::Arrived>,
    /// Coordinators of removed devices, waiting for the FFI layer to join
    /// them off the runtime lock: a join under the lock would wait for a
    /// worker that is itself waiting for the lock.
    retired_remote_syncs: Vec<session_sync::SessionSyncHandle>,
    /// The last connection test of each device, kept apart from the device
    /// rows because those are rebuilt with every catalog.
    remote_device_tests: HashMap<String, crate::model::DeviceTestSnapshot>,
    /// Each helper device whose switch paired its machine and waits for
    /// that machine's grant to be active (`device_switch`). Never saved: a
    /// switch is one ask of the operator, asked again after a restart.
    device_switches: HashMap<String, device_switch::DeviceSwitch>,
    /// Devices whose registration was rewritten to their machine's
    /// connection and is not saved yet; each takes that connection once a
    /// save holds it (`device_switch`).
    device_switch_saving: HashMap<String, device_switch::SwitchSaving>,
    /// How many terminals each device's switch could not take up again
    /// (`DeviceSnapshot::not_carried`), by device; an entry goes with its
    /// device.
    device_not_carried: HashMap<String, u32>,
    /// The step each device's switch is at while hided runs one
    /// (`DeviceSnapshot::switch_step`): one entry for a registered device,
    /// dropped when hided says the switch ended or the device is removed.
    device_switch_steps: HashMap<String, crate::model::DeviceSwitchStep>,
    /// Each device's helper connection and the consent it runs under.
    device_hosts: HashMap<String, hosts::DeviceHost>,
    /// When each device's lost or failed link is tried again.
    device_host_retries: HashMap<String, hosts::HostRetry>,
    /// Each device's dials that have not ended (a working link's included,
    /// until its `ssh` is reaped), kept past the device's removal, so the
    /// next one for that device waits for them.
    device_attempts: HashMap<String, Vec<crate::remote::Cancel>>,
    /// The devices for which an attempt that may wake the machine was asked
    /// while one that may not was running (`hosts::HostAttempt`): should
    /// that one find the machine off, the next one may wake it.
    device_wake_pending: HashSet<String>,
    /// The last sign-in question number, for every device
    /// (`device_sign_in`); never reset.
    last_sign_in_question: u64,
    /// The last helper attempt number, for every device. Never reset, so an
    /// answer from an attempt made before a device was removed and added
    /// again under the same id cannot match the new attempt.
    last_host_generation: u64,
    /// The device and folder `snapshot.changes` was read for.
    changes_published_key: Option<crate::changes::ChangesKey>,
    checkout_header: checkout_git::State,
    fetch: fetch::State,
    /// Each device's session as its engine reported it, before its projects
    /// are grouped from the helper's facts (`device_catalog`).
    device_raw_sessions: HashMap<String, RemoteSessionSnapshot>,
    device_facts: HashMap<String, crate::device_catalog::DeviceFacts>,
    /// The home folder each connected device's helper reported at its Hello
    /// as its filesystem names it (`Hello::home_real`), the one project whose
    /// size is never measured (PRD home-folder-project D-06). This machine's
    /// is `home_real`.
    device_homes: HashMap<String, String>,
    /// This machine's home as its filesystem names it, read once at launch.
    home_real: Option<PathBuf>,
    /// Each device checkout's last tab the device's engine had in focus, by
    /// device then checkout id: what opening the row brings forward (PRD
    /// checkout-workspace-binding B5, D-13), as `visible_tab_ids` is here.
    /// Pruned to the checkouts the device's session lists.
    device_recent_tabs: HashMap<String, HashMap<String, String>>,
    /// Each device's repositories' worktrees, read through its helper
    /// (`hide_host::worktrees`); the device's rows carry them.
    device_worktrees: HashMap<String, crate::device_catalog::DeviceWorktrees>,
    /// The TCP listeners of each node that dials this core, read through its
    /// link; that device's panes carry them (PRD core-host-node-remote-core
    /// B13). An SSH device's listeners are not read, so its panes have none.
    device_ports: HashMap<String, Vec<crate::model::ListeningPortSnapshot>>,
    /// What each node that dials this core measured of its own projects.
    device_disk: HashMap<String, Vec<crate::model::DiskUsageSnapshot>>,
    /// The pull requests of each node that dials this core, read here by
    /// repository name, and when each of its repositories was last asked.
    device_github: HashMap<String, crate::model::GithubSnapshot>,
    device_github_reads: HashMap<(String, String), DeviceGithubRead>,
    /// The generation of each node repository's last answered read, which a
    /// Memory promotion's verdict waits for (`memory_promotion.rs`).
    device_github_read_generation: HashMap<(String, String), u64>,
    /// How many of each device's projects the pull-request read left out at
    /// its cap, last logged.
    device_github_over_limit: HashMap<String, usize>,
    /// Clone identities requested by spawns, oldest first, at most
    /// `MISSION_FOLDER_READ_LIMIT`. Unlisted folders supply their own origin.
    mission_folder_reads: Vec<missions::SpawnFolder>,
    /// This machine's file host: the helper's dispatch, run in place.
    own_node: Arc<dyn crate::node_access::NodeLink>,
    /// Opens the transport to each registered device; the node that holds
    /// the SSH configuration implements it, so the core never reads `~/.ssh`.
    devices: Arc<dyn DeviceConnector>,
    /// Where each open file tab's saves go.
    document_places: HashMap<String, crate::files::DocumentPlace>,
    /// Each file tab's save in flight, the newest draft waiting behind it,
    /// and a save whose answer was lost.
    document_saves: HashMap<String, documents::SaveSlot>,
    /// Remote reads not yet shown as tabs, by tab id, with the generation
    /// that fences a late answer.
    document_opens: HashMap<String, documents::OpenRequest>,
    next_document_generation: u64,
    host_helper_root: String,
    host_cli_dir: String,
    live: Option<LiveContext>,
    remote_controls: HashMap<String, RemoteControlContext>,
    remote_file_transports: HashMap<String, devices::DeviceReach>,
    remote_control_requests: VecDeque<(String, String)>,
    /// Remote mutations waiting for a transport answer or fresh topology,
    /// keyed by target and request id.
    remote_operations: HashMap<(String, String), PendingRemoteOperation>,
    /// Advances when a remote target's session connects or drops, so a late
    /// answer from an older connection cannot settle a newer request.
    remote_connection_generations: HashMap<String, u64>,
    remote_tab_creations_in_flight: HashSet<(String, String, String, RemoteTabCreationIdentity)>,
    /// The terminals device projects' registrations open on their own,
    /// waiting for the folder's confirmation or for the device's answer.
    registration_terminals: VecDeque<device_catalog::RegistrationTerminal>,
    /// Every node's terminals (PRD core-host-node-terminal): the core tells
    /// them which panes attach and hears their state back; keys and output
    /// never pass here.
    terminals: Arc<dyn hide_node_link::terminal::TerminalRoutes>,
    /// What this machine's import record keeps of the Herdr panes not moved
    /// into the core's own engine yet, which the local cleanup leaves alone
    /// (PRD engine-bundle-4-herdr-removal D-25); nothing on Herdr.
    import_held: Arc<crate::herdr_import::Held>,
    /// Each pane's attach state as its node last reported it, which the
    /// terminal projection shows.
    terminal_states: HashMap<String, hide_node_link::terminal::PaneTerminalState>,
    /// Panes a node was asked to attach and not yet told to forget, whether
    /// or not its first report has arrived: a pane retired before then is
    /// forgotten at its node too.
    terminal_attach_requested: HashSet<String>,
    /// What the nodes were last told is on screen, asleep and closing, so
    /// only a change is sent.
    terminal_intents: terminal::TerminalIntents,
    /// Which panes take no input while their agent ends, sleeps or wakes,
    /// asked at the write by the writers that bypass a node's terminal.
    input_gate: Arc<crate::input_gate::PaneInputGate>,
    next_remote_file_generation: u64,
    attachment: Option<attachments::PendingAttachment>,
    attachment_rejection: Option<crate::model::AsyncOperationSnapshot>,
    attachment_worker: Option<thread::JoinHandle<()>>,
    terminal_sizes: HashMap<String, (u16, u16)>,
    /// Each measured tab's columns and rows, by tab id, as the window that
    /// last measured one of its panes drew it then (`measure_pane_tab`): a
    /// split made while the tab is off screen changes a pane's share, never
    /// the tab, and a pane that moves to another tab takes no measure there.
    tab_cells: HashMap<String, (f64, f64)>,
    /// Until when the operation tick last looked for pane moves whose retry
    /// interval ended (`tick_relocation_retries`).
    relocation_retries_looked_ms: u64,
    /// What the window drawing each pane measured with its grid, which the
    /// pane floor judges by (`pane_floor`).
    floor_reports: pane_floor::FloorReports,
    /// The tabs that have been on screen, most recent first. An attach lives
    /// for as long as its tab is in this window; every other pane's session is
    /// released. A pane's holder serves one attach at a time, so an attach
    /// nobody is looking at would hold its holder connection for the life of
    /// the process.
    /// Delegated child panes Hide has asked the engine to move out of their
    /// parent's tab, and when it asked. A move that fails is retried quietly
    /// on a later ingest; it never reaches the pane header, because the
    /// operator did not ask for the move and cannot act on its failure
    /// (PRD B2, D-45).
    pane_relocations_in_flight: BTreeMap<String, Relocation>,
    /// The spawns that owe their tab a group (`spawn_group`).
    spawn_groups: spawn_group::SpawnGroups,
    /// What Hide's hook last reported for each pane, read out of the pane
    /// tokens the session snapshot already carries. Kept between ingests so
    /// the projection does not have to hold the whole payload alive.
    pane_hook_tokens: BTreeMap<String, crate::agent_hooks::PaneHookTokens>,
    /// The hook-install state of each runtime, read off the coordinator
    /// thread. `None` until that first read lands, which reads as "not known
    /// yet" rather than as "not installed".
    hook_diagnosis: Option<hide_agent_hooks::Diagnosis>,
    /// What each registered device's hook diagnosis last said, keyed by
    /// device id, for the agent versions its panes run
    /// (`Runtime::composer_version`). The core's own node is `hook_diagnosis`.
    /// A device's coordinator reads it (`kit::DeviceDiagnosisReader`); an
    /// entry goes with its device, so it is bounded by the device list.
    device_hook_diagnoses: BTreeMap<String, hide_agent_hooks::Diagnosis>,
    /// Each machine's install kit as its last check found it, keyed by
    /// device id (the core's own node id for this Mac); `runtime/kit.rs`
    /// owns it.
    kit_states: BTreeMap<String, crate::model::KitSnapshot>,
    /// Once per unknown id/device during this runtime, with a hard bound.
    unknown_kit_agents: BTreeSet<(String, String)>,
    unknown_kit_agents_limit_reported: bool,
    /// The install this Mac's kit worker runs next, merged across requests.
    local_kit_pending: Option<hide_kit::Scope>,
    /// The wizard's first step waits for the kit pass its Continue queued
    /// (`runtime/first_run.rs`); session-only, since a relaunch reopens the
    /// step and its next Continue asks again.
    first_run_apply: Option<first_run::FirstRunApply>,
    /// Moving this machine's Herdr save into the core's own engine
    /// (`runtime/herdr_import.rs`); session-only.
    herdr_import: herdr_import::Import,
    /// The Desk room and its one Desk process (`runtime/desk.rs`).
    desk: desk::Desk,
    agent_commands: crate::agent_commands::AgentCommands,
    /// External tools' connections (PRD hide-external-control).
    access: access::AccessRuntime,
    automations: automations::AutomationsRuntime,
    /// When this Mac's kit is next re-read while Settings is on screen.
    local_kit_next_status: Option<Instant>,
    /// A Settings tab asked for one read of this Mac's kit.
    local_kit_check_requested: bool,
    /// Whether this Mac's `KitPump` worker thread is running and can answer
    /// `ask_start_read`. False in bare runtime unit tests without a pump.
    local_kit_running: bool,
    /// When each machine's kit last confirmed a Codex daemon capability
    /// (`codex_daemon.is_some()`), used to bound re-checks of `Unsupported`
    /// (`codex_launch::UNSUPPORTED_RECHECK_INTERVAL`).
    codex_capability_checked_at: BTreeMap<String, Instant>,
    /// The kit call each device's helper runs next, merged across requests,
    /// keyed by device id.
    device_kit_pending: BTreeMap<String, KitJob>,
    /// Each machine's store work, schedule and new-session marks
    /// (`runtime/kit_store.rs`).
    stores: kit_store::Stores,
    /// The `hide skill` / `hide mcp` commands waiting (`store_cli`).
    store_runs: store_cli::StoreRuns,
    /// The passes spawns asked of each machine's kit before starting an
    /// agent there, by device id (`runtime/start_hook.rs`); one entry per
    /// machine, dropped with the device's kit work.
    start_passes: start_hook::StartPassLedger,
    /// The devices whose last kit report said they wait for the first-run
    /// agent choice, and whether this run already sent it: a device is sent
    /// the choice once, so a device that keeps waiting (its record would not
    /// save) is reported once instead of asked on every report.
    device_first_run_choice: BTreeMap<String, kit::FirstRunChoice>,
    /// Devices whose kit worker is running; at most one per device.
    device_kit_running: BTreeSet<String>,
    /// The numbered run of each device's shared-server turn-off its worker
    /// took: only the answer for the run still current settles the request,
    /// so a late answer from a connection that ended changes nothing (PRD
    /// codex-daemon-apply B11).
    codex_daemon_off_running: BTreeMap<String, u64>,
    /// The last turn-off run handed out.
    codex_daemon_off_runs: u64,
    /// The removal each removed device's kit worker runs next, holding the
    /// helper connection it runs on.
    device_kit_removals: BTreeMap<String, DeviceKitCall>,
    /// Removed devices whose kit is still coming off; a new connection to
    /// one waits for it.
    device_kit_removing: BTreeSet<String>,
    /// The operator's background AI choice as the core holds it. `None` until
    /// the coordinator's first read lands, which reads as "not known yet"
    /// rather than as "the defaults".
    ai_settings: Option<hide_ai::AiSettings>,
    /// A choice waiting for the coordinator to write it to the settings file
    /// off the mutex, the same way an approved hook install waits.
    pending_ai_settings_save: Option<hide_ai::AiSettings>,
    /// What each machine last told of its own work, by connection id, from
    /// when it arrives until that machine tells no more: its stream ended
    /// (PRD device-connect-iroh D-50). `navigator.peer_work` lists the ones
    /// of connected machines this core opens, so a list that arrives before
    /// the paired machines' list says so shows when it does.
    peer_told: BTreeMap<String, crate::peer_work::Told>,
    /// True while the Background AI group is on screen, which is the only
    /// time the provider probe runs.
    ai_observing: bool,
    /// A start surface shows its model menu; reads the catalog only.
    ai_start_observing: bool,
    /// How many Hide AI reads have landed (`ingest_background_ai`), so a
    /// one-shot ask can tell whether a read came since it was made.
    ai_reads: u64,
    /// One more read of the sign-ins and the model lists was asked for (Hide
    /// Bot switched on, settings copied in): the count of reads at the ask,
    /// which holds the providers observed until the next read lands and then
    /// clears itself. A list never read needs no ask
    /// (`Runtime::model_lists_unread`).
    ai_catalog_read_asked: Option<u64>,
    /// What the providers last answered. Held beside the snapshot so a
    /// changed choice can restamp the rows without asking again.
    background_ai_providers: Vec<crate::model::BackgroundAiProviderSnapshot>,
    usage_window_visible: bool,
    /// A connected phone shows the usage (`phone_viewing`).
    usage_phone_shown: bool,
    usage_ledger_client: Option<crate::usage_ledger::worker::Client>,
    /// This machine's own usage days as the ledger last read them, which
    /// a machine that opens this one is handed when it asks.
    ledger_own: crate::usage_ledger::worker::Own,
    usage_popover_open: bool,
    usage_popover_open_generation: u64,
    /// The usage limit and the weekly figures the label and Memory routers
    /// judge each request by; written from the settings and the usage rows
    /// (`runtime/usage_limit.rs`).
    usage_limits: Arc<hide_ai::UsageLimits>,
    /// What each machine lists of its profiles, which every Hide AI router
    /// asks and parks a usage limit by (`refresh_ai_profiles`).
    ai_profiles: Arc<crate::ai::ItemProfiles>,
    /// Where every router tells what its attempts cost; the usage ledger
    /// worker drains it (`runtime/usage_ledger.rs`).
    ai_usage: Arc<crate::usage_ledger::ai_usage::AiUsageQueue>,
    product_analytics: Option<Arc<dyn crate::product_analytics::Sink>>,
    /// Where a settled screen question goes once its answer is on disk
    /// (`Core::on_screen_answer`, mission-156 takeover): the desktop host
    /// holding the request runs or drops it.
    screen_answers: Option<Arc<dyn Fn(crate::model::ScreenAnswer) + Send + Sync>>,
    device_connect_analytics: device_analytics::Attempts,
    /// Whether the diagnostic log last said the order is paused by the limit.
    usage_pause_announced: bool,
    recent_visible_tabs: Vec<String>,
    /// Panes a window shows outside their tab (`pane_viewing.rs`).
    pane_viewing: pane_viewing::PaneViewing,
    pending_tab_rename: Option<rename::PendingRename>,
    /// Panes Hide has asked the engine to close. The pane's PTY closes first, so the
    /// attach ends before the engine's session drops the pane and the pane
    /// is still on screen when its transport reports the close. Projecting
    /// that as a failure is what put "terminal attach ended" on screen for one
    /// frame every time the operator closed a pane.
    panes_closing: HashSet<String>,
    /// Closes of an agent together with its descendants, deepest first
    /// (`tree_close.rs`). At most `TREE_CLOSE_ACTIVE_LIMIT` at once.
    tree_closes: Vec<tree_close::TreeClose>,
    next_tree_close_id: u64,
    /// What each `close_tree` records for Reopen closed while its panes
    /// close, until its one reopen unit is on `recent_closed`
    /// (`tree_reopen.rs`).
    tree_reopen_captures: Vec<tree_reopen::TreeCapture>,
    /// The tree unit being reopened, one member at a time.
    tree_reopen: Option<tree_reopen::TreeReopen>,
    /// Registrations of reopened agents waiting for their new pane to take
    /// them over (`closed_registrations.rs`).
    reopen_continuations: Vec<closed_registrations::Continuation>,
    /// The closed registrations whose letters a Reopen bringing them back
    /// already ended in the delivery store (`closed_registrations::settle_reopen`).
    reopen_settled: std::collections::BTreeSet<String>,
    /// User-initiated local closes, newest last. Memory only by contract.
    recent_closed: VecDeque<ClosedItem>,
    /// User closes in request order. A close is promoted onto
    /// `recent_closed` only from the front of this queue and only once its
    /// topology is confirmed, so the confirmed stack keeps the order the
    /// operator closed things in (PRD D-11).
    close_capture_order: VecDeque<String>,
    close_operations: HashMap<String, PendingClose>,
    close_status_checks_in_flight: HashSet<String>,
    /// One bounded read-only sleeping-session inspection, independent of
    /// durable transition admission. A generation fences its late reply.
    dormant_status_check: Option<(crate::agent_sleep::SleepId, u64)>,
    /// The local checkout paths the project list showed when the rows of
    /// owner-less sleeping sessions were last derived, as an order-free
    /// fingerprint: those rows follow the list only when it changes.
    unowned_dormant_listing: Option<u64>,
    pane_operations: HashMap<String, PendingPaneOperation>,
    /// The last complete raw layout the engine confirmed for each tab. Mutation
    /// operations compare fresh geometry with this value, because a model
    /// layout has pane ids and split ratios but no PTY rectangle to confirm a
    /// resize against.
    confirmed_pane_layout_signatures: HashMap<String, PaneTopologySignature>,
    /// Stage times of each Hide-started tab creation and pane operation
    /// (PRD instant-pane-topology D-14).
    op_timings: op_timing::OpTimings,
    /// The creation requests keys are sent against before the engine names their
    /// pane (PRD instant-pane-topology D-11); the node holds the keys.
    input_requests: terminal_input::InputRequests,
    /// A pane close that waited in its tab's line, by close key: the place
    /// it held there, which orders its drawing among the line's other
    /// predictions. Pruned to the live closes on each insert.
    close_line_places: HashMap<String, (u64, u64)>,
    /// A session update is being applied: the navigator still shows the one
    /// it replaces, so a close waiting in a tab's line starts only after it.
    ingesting_session: bool,
    /// A tab's line is being pumped; see `pump_geometry_queue`.
    pumping_geometry: bool,
    /// The engine's confirmed layout of each tab with a drawn prediction, as the
    /// last session showed it; a new request is predicted on it rather than
    /// on the drawing.
    confirmed_layouts: HashMap<String, crate::model::PaneLayoutSnapshot>,
    /// Per tab, the closes drawn on the canvas ahead of the engine; set with every
    /// session overlay and read by the layout writers.
    drawn_closes: HashMap<String, Vec<pane_prediction::Prediction>>,
    /// Created tabs drawn until the engine's layout for them arrives (D-05).
    provisional_tabs: Vec<drawn_ahead::ProvisionalTab>,
    /// Panes a read of the engine's own showed before its event stream did; their
    /// absence from the stream retires nothing until it lays them out.
    read_ahead: read_ahead::ReadAhead,
    recent_closed_sequence: u64,
    reopen_in_flight: Option<String>,
    /// A reopen asked for while this machine's newest close was still
    /// settling: it runs once that close completes, and is dropped by any
    /// other outcome or by a newer close.
    reopen_after_close: Option<String>,
    /// Advances on every `set_live`, so a worker started against an earlier
    /// local engine connection cannot settle an operation on the current one.
    live_generation: u64,
    /// The checkout each tab Hide created was created for, keyed by the tab
    /// id the engine acknowledged; it decides the tab's checkout instead of the
    /// pane cwd (`session.rs`, `CreatedTabCheckout`).
    created_tab_checkouts: BTreeMap<String, session::CreatedTabCheckout>,
    /// The same record for tabs created on a device, by target and the tab id
    /// that device's engine gave it.
    created_device_tabs: BTreeMap<(String, String), session::CreatedTabCheckout>,
    /// Wakes the local coordinator to read the session again now, when the
    /// core draws something ahead of the engine or takes it back (PRD
    /// instant-pane-topology D-05, D-07). None until the coordinator starts,
    /// and in tests, which ingest the session themselves.
    republish_waker: Option<session_sync::RepublishWaker>,
    /// A republish was asked for since a test last looked.
    #[cfg(test)]
    republish_requested: bool,
    /// The clock the birth window is measured on: monotonic, so a wall-clock
    /// step cannot end it early, and replaceable so a test moves it rather
    /// than waiting (`session.rs`, `BirthClock`).
    birth_clock: session::BirthClock,
    next_async_operation_id: u64,
    workspace_creations_in_flight: HashSet<String>,
    /// The daemon has listed all guest panes saved before this start.
    guests_resumed: bool,
    /// `hide <path>` requests by id, each waiting on or settled by the
    /// registration it started (`project_open`).
    project_opens: project_open::ProjectOpens,
    /// Rows the engine shows without a registration whose machine is judging
    /// their folder for a pin or a closing last pane, by row id
    /// (`projects::RowPending`).
    row_registrations: HashMap<String, projects::RowPending>,
    row_registration_generation: u64,
    /// Each open file tab's document, edited under a number so a snapshot
    /// read re-sends a View document only when it moved.
    editor_documents: HashMap<String, Edited<EditorDocumentSnapshot>>,
    archive_documents: HashMap<String, ArchiveDetailSnapshot>,
    session_catalog_rows: Vec<SessionRowSnapshot>,
    memory_sessions_load_in_flight: bool,
    memory_sessions_load_pending: bool,
    memory_sessions_load_generation: u64,
    archive_detail_load_generation: u64,
    /// What the link worker was last handed, and its panel reads.
    links_work: links::LinksWork,
    /// The answers sent from a pane's own sheet (`asks_answer.rs`).
    asks_answer: asks_answer::AsksAnswerWork,
    /// The read of one whole answer, a turn card's or the one a question was
    /// asked in (`turn_answer.rs`).
    turn_answer_work: turn_answer::TurnAnswerWork,
    /// The one session thread a screen has open (`runtime/session_thread.rs`).
    session_thread: session_thread::ThreadWork,
    /// The pages the open conversation's session cards were read for
    /// (`runtime/desk/thread_cards.rs`).
    thread_cards: desk::thread_cards::ThreadCards,
    /// The operator's words held for each pane's agent until it rests, and
    /// their file (`runtime/input_queue.rs`, PRD desk-queue).
    input_queue: input_queue::InputQueueWork,
    /// Words each pane's terminal input was last read to hold, which the
    /// strip above its conversation box shows (`runtime/leftover.rs`).
    leftovers: leftover::Leftovers,
    backlog_work: backlog::BacklogWork,
    issue_detail_work: issues::IssueDetailWork,
    /// The minute the PRs tool's list was last judged against the clock
    /// (`runtime/request_view.rs`, `tick_work_clock`).
    work_clock_minute: u64,
    /// This machine's last midnight, which the ended to-dos stand by while
    /// the task board is on (`runtime/todos.rs`).
    todo_day: Option<u64>,
    todo_runs: todos::TodoRuns,
    /// Project Memory's background pass, receipts and analysis state
    /// (`runtime/memory_analysis.rs`).
    memory_work: memory_analysis::MemoryWork,
    /// The named Project's Memory reads and action (`runtime/project_memory.rs`).
    project_memory: project_memory::ProjectMemoryWork,
    /// The Hide AI tool's 제안 tab (`runtime/suggestions.rs`).
    suggestions_work: suggestions::SuggestionsWork,
    /// Whether GitHub's base of a Project takes a direct push.
    base_push_work: base_push::BasePushWork,
    editor_tab_history: Vec<String>,
    worker_context: Option<RuntimeWorkerContext>,
    /// A change of a machine's agent profiles is under way
    /// (`runtime/agent_profiles.rs`): one at a time, for every machine.
    agent_profile_busy: bool,
    /// The profiles being started and removed (`launch::holds`): a start
    /// and a removal of one profile see each other under this lock.
    pub(crate) profile_holds: Arc<crate::launch::holds::ProfileHolds>,
    /// The account each pane's agent runs in as its hook reported it, by
    /// the pane's id (`runtime/account_reports.rs`).
    reported_accounts: BTreeMap<String, account_reports::ReportedAccount>,
    /// Raised each time `reported_accounts` moves, so the label reads take
    /// them again (`account_launches`).
    reported_edit: u64,
    /// The profiles whose last start ran in another account than their own,
    /// by machine and id (`runtime/account_reports.rs`, D-35).
    wrapper_folders: BTreeMap<(String, String), (u64, bool)>,
    /// When an agent last worked or waited on the operator; 0 until one has.
    agent_worked_at_unix_ms: u64,
    /// What the operator looks at: this machine's chosen pane, the device in
    /// front and the phones' agents, written only through `runtime/look.rs`.
    look: look::LookInputs,
    /// The look each machine's rows were last read with
    /// (`agents::OperatorLook`); `follow_operator_look` reads every row
    /// again only when the operator's look has moved from it. Memory only.
    read_look: agents::OperatorLook,
    /// The read axis's view of the current connection to the local engine
    /// server and to each device's: the mark that names the server and the
    /// panes settled on it so far (`agent_state::ReadConnection`). Memory
    /// only; every connection starts a new one.
    local_read_connection: crate::agent_state::ReadConnection,
    /// One per device target that has connected, so at most one per
    /// registered device.
    remote_read_connections: BTreeMap<String, crate::agent_state::ReadConnection>,
    /// Numbers the marks this process makes, so two connections made in the
    /// same millisecond still get different marks.
    read_marks_made: u64,
    /// The tab Hide is showing in each checkout it has been asked about.
    ///
    /// Hide owns the visible tab. The navigator is rebuilt from the engine's
    /// session on every update, so the choice has to live outside it or every
    /// tick would hand the decision back to the engine.
    visible_tab_ids: BTreeMap<String, String>,
    /// The tab moves that have left for the engine and not been answered, in the
    /// order they left: tab focuses, the tab moves of pane focuses, and tabs
    /// created with focus. Which engine move is Hide's own answer, and when a
    /// move the engine makes is followed, are read from it (`tab_focus.rs`).
    tab_focus_requests: Vec<tab_focus::TabFocusRequest>,
    /// How many of the engine's tab moves have been read, and of which
    /// engine count, so the next session says which moves are new.
    engine_tab_moves_read: Option<(u64, u64)>,
    /// The tabs active in their engine workspaces at the last session.
    /// When moves were dropped, the difference from it stands in for them.
    engine_active_tabs_seen: BTreeSet<String>,
    /// The tab the engine had focused at the last session update. A follow needs
    /// the engine's focus to have moved; a focused tab that merely differs from
    /// Hide's, as it does after a notification the engine never answered, is not
    /// an operator action and is not followed.
    engine_focused_tab_seen: Option<String>,
    engine_tab_focus_seen: Option<crate::sidebar::SessionTabFocus>,
    /// The pane focus Hide has told the engine about and is still waiting to see
    /// confirmed.
    pending_pane_focus: Option<PendingViewFocus>,
    pane_focus_in_flight: Option<PendingPaneFocusControl>,
    next_pane_focus_serial: u64,
    /// The one ordered lane the local tab and pane focus controls travel on.
    control_lane: ControlLane,
    /// The lane serial of the newest focus the operator asked for. A tab Hide
    /// creates takes the screen only when no focus was asked for after it.
    last_view_intent_serial: u64,
    /// The tabs the engine most recently reported active in their own workspaces.
    /// A pane layout remembers a focused pane even while its tab is hidden,
    /// so the layout alone cannot confirm a pane-focus request.
    /// True until the first live session snapshot has been ingested. The pane
    /// and checkout ids loaded from disk describe a session that ended, so
    /// they are a restore hint rather than a user selection: the first
    /// snapshot that disagrees with them retargets silently. A selection the
    /// user makes against a live session is authoritative, and its
    /// disappearance stays a reported error.
    restore_hint_pending: bool,
    /// The engine workspaces the last session snapshot reported. A catalog
    /// rebuild triggered by a registration change is not a session update, so
    /// it reuses these rather than briefly emptying the navigator.
    last_session_spaces: Vec<workspace::SessionSpace>,
    /// Whether a window draws the snapshot (`ui_attached`); a core no daemon
    /// told otherwise is drawn.
    ui_attached: bool,
    /// The saved state this start could not read was set aside, and no window
    /// was told yet.
    state_set_aside: bool,
    /// The View store's generation the rows' unseen Views were last laid
    /// against (`settle_unseen_views`).
    unseen_laid_generation: u64,
    /// The last labels the local session-sync coordinator published, laid on
    /// every local projection this runtime ingests, whichever path brings it.
    label_overlay: crate::labels::overlay::LabelOverlay,
    /// The agents that moved their conversation to their own background
    /// session, outside their pane (`in_background.rs`), laid by each
    /// machine's observation pass (`Runtime::observe_delivery`).
    agents_in_background: in_background::AgentsInBackground,
    /// What each pane's agent hook last reported (`agent_hooks::facts`),
    /// shared with the device coordinators that lay it on their sessions.
    hook_facts: crate::agent_hooks::facts::SharedHookFacts,
    /// Each pane's turn, kept between passes and laid with the hook facts
    /// (`agent_state::agent_turn`, the one place a turn is made).
    turns: crate::agent_state::agent_turn::Turns,
    /// The hook tokens the last local session laid, by pane, until the next
    /// session replaces them.
    local_hook_tokens: BTreeMap<String, crate::agent_hooks::PaneHookTokens>,
    /// The label store and analyzer every session-sync coordinator's worker
    /// shares; `None` when the core was made without them (tests).
    label_services: Option<std::sync::Arc<crate::labels::LabelServices>>,
    /// GitHub's creation time of every pull request read, which the label
    /// workers judge their sessions' sightings against (PRD
    /// overview-request-view D-31); replaced only when it changes.
    pull_request_times: std::sync::Arc<crate::labels::facts::PullRequestTimes>,
    /// Some window shows the request view, and when its pending checks were
    /// last looked at (PRD overview-request-view D-32).
    request_view_observed: bool,
    pending_checks_read_at: Option<std::time::Instant>,
    /// What each of this Mac's rows waited on in a pull request's checks
    /// (`checks_wait`).
    checks_memory: checks_wait::ChecksMemory,
    issue_tokens: crate::engine::tokens::IssueTokens,
    issue_candidates: BTreeMap<String, crate::issues::IssueCandidate>,
    issue_write_pending: Option<issues::IssueWritePending>,
    unconfirmed_issue_tokens: BTreeMap<String, issues::UnconfirmedIssueToken>,
    /// The same, for each node that dials this core, by its engine's
    /// workspace ids; kept while the node's session is.
    unconfirmed_node_issue_tokens:
        BTreeMap<String, BTreeMap<String, issues::UnconfirmedIssueToken>>,
    /// The malformed link value each checkout's chain last logged, so one
    /// that stays malformed is logged once rather than on every pass.
    invalid_links: issues::InvalidLinks,
    /// Every project's Local issues, read when the runtime is created; `Err`
    /// holds why the file could not be read, and then no change is accepted,
    /// so a damaged file is never replaced by a partial one.
    local_issues: Result<crate::local_issues::LocalIssueStore, String>,
    /// Absent keeps Local issues in memory only (`CoreOptions::local_issues_path`).
    local_issues_path: Option<PathBuf>,
    /// The save thread's flags, as `state_save_pending`/`state_save_active`.
    local_issues_save_pending: bool,
    local_issues_save_active: bool,
    /// Each checkout's Local issue number, for a project that reads Local
    /// issues; `sync_issues` fills it from the same chain a GitHub link uses.
    local_issue_links: BTreeMap<String, u32>,
    /// The one running GitHub search and the one waiting behind it
    /// (`issues::GithubSearchWork`).
    github_search: issues::GithubSearchWork,
    /// The checkout whose Hide link a Local `pr_link_issue` waits on: its
    /// answer in `ingest_issue_operation_result` settles `pr_work.link`.
    pr_link_checkout: Option<String>,
    /// How the agent a task starts is launched: its first prompt and its
    /// CLI arguments (the model, a Home agent's project folders), by task
    /// id. Kept off the snapshot: an issue body or a request has no business
    /// on the wire after the surface that sent it.
    task_agent_launch: Option<TaskAgentLaunch>,
    /// The panes whose agent a task started with the operator's first
    /// prompt, kept until the engine reports that agent (`lay_start_prompts`).
    start_prompts: BTreeSet<String>,
    group_start: Option<group_starts::ActiveStart>,
    task_start_focus: Option<group_starts::TaskStartFocus>,
    group_start_saves: Vec<group_starts::SaveWaiter>,
    pane_moves: BTreeMap<String, pane_move::Operation>,
    pane_move_saves: Vec<pane_move::SaveWaiter>,
    pane_move_preview: pane_move_preview::Preview,
    /// How the pane a task created says its shell has finished starting,
    /// by task id, for that task's agent start.
    task_pane_shell: Option<(u64, crate::agent_start::ShellStart)>,
    /// The devices whose old Home retirement is with their helper now.
    home_retiring: HashSet<String>,
    /// Devices whose old Home was renamed to `hide` and is waiting for a save
    /// that holds the name before its helper is asked to remove the marker
    /// (`home_retire.rs`).
    home_settling: HashSet<String>,
    /// The catalog and root index most recently accepted from the sync
    /// coordinator, reused when a later precomputation arrives stale so the
    /// reconcile never rebuilds under the runtime lock.
    last_accepted_catalog: Option<Vec<WorkspaceSnapshot>>,
    /// The path facts the accepted catalog was built from.
    catalog_paths: Arc<workspace::PathIndex>,
    /// Whether the sync coordinator has handed this runtime a catalog. From
    /// then on the coordinator is what asks the node, off the lock, and a
    /// session applied without a catalog reads the last paths it brought.
    catalog_from_coordinator: bool,
    /// The strip order each local checkout has, as strip entry ids. It is
    /// memory only by decision: the engine persists its own tab order and file tabs
    /// do not survive a restart, so there is nothing here worth writing to
    /// disk. Without it an engine tab created next to open file tabs would land
    /// in front of them instead of at the end of the strip.
    checkout_tab_order: BTreeMap<String, Vec<String>>,
    /// Every engine workspace's whole tab list, in the engine's order, keyed by the
    /// engine workspace id. A checkout holds only the tabs whose panes sit in
    /// its own directory, so one workspace's tabs can be split across a
    /// repository and its worktrees. `tab.move` counts its insertion index in
    /// the workspace's list, not in a checkout's part of it, so the index has
    /// to be read off this list or the tab lands somewhere else.
    engine_workspace_tab_order: BTreeMap<String, Vec<String>>,
    engine_worktrees: BTreeMap<String, crate::domain::WorktreeProjection>,
    /// The arrangement a reorder asked for and the engine has not reported yet,
    /// per checkout. The engine owns where its own tabs sit, so a drag that moves
    /// one of them is held here rather than written into the strip: an
    /// arrangement written early would show the file slots moved and the
    /// engine slots not, and a refusal would have nothing to revert to.
    pending_tab_move: BTreeMap<String, PendingTabMove>,
    /// Numbers each reorder request so a result that a later drag has already
    /// superseded cannot cancel the newer one.
    next_tab_move_generation: u64,
    /// Workspace/active-tab pairs the engine named that the navigator could not
    /// place, as `<workspace id>/<tab id>`. Session sync reconciles once a
    /// second, so the diagnostic is emitted when the set changes rather than
    /// on every tick.
    unresolved_active_tabs: BTreeSet<String>,
    /// Panes whose fork has been started and not yet answered, by source
    /// pane. `agent.start` blocks until the agent has started, so without this
    /// a second activation during that wait would bill a second session.
    forks_in_flight: HashMap<String, agents::PendingFork>,
    /// The last keyboard move made for a fork (`agents::ForkFocus`).
    fork_focus: Option<agents::ForkFocus>,
    /// When the agent sleep decision may run next; the coordinator ticks every
    /// 250 ms and the decision runs once a minute (PRD agent-sleep).
    agent_sleep_next_decision_unix_ms: u64,
    /// The same for each node that dials this core (PRD
    /// core-host-node-remote-core B13); one entry per registered node.
    node_sleep_next_decision_unix_ms: HashMap<String, u64>,
    /// The tabs each such node's screen showed at its last session, so a
    /// tab its engine brings forward is a visit (B12).
    node_sleep_shown_tabs: HashMap<String, Vec<String>>,
    /// Panes whose agent would not end, and until when they are left alone (B8).
    agent_sleep_backoff: HashMap<String, agent_sleep::Backoff>,
    /// The panes whose agent moves to another profile of its own, and how
    /// each move ended until its caller is told (`hide agent switch`).
    agent_switches: HashMap<String, agent_sleep::switch::AgentSwitch>,
    /// The accounts that refused each pane's agent, one a pane, dropped with
    /// it.
    auto_switch_tried: HashMap<String, agent_sleep::auto_switch::Tried>,
    /// Each machine's last memory pressure answer, by device id (the core's
    /// own under its node id), which each machine's coordinator reads off
    /// the lock and the minute decision acts on: one entry per machine.
    memory_pressure: HashMap<String, crate::memory_pressure::PressureReading>,
    /// When the engine took each wake's start, for the panes still waking: one
    /// whose agent has not appeared by the start's deadline failed.
    agent_wake_started: HashMap<String, u64>,
    /// The wakes letters to sleeping agents ask for, and the letters a
    /// failed one leaves waiting (PRD mission-worker-sleep).
    letter_wakes: agent_sleep::letters::LetterWakes,
    /// Letters to and from other machines' cores (`core_calls`).
    core_letters: core_calls::CoreLetters,
    /// The letters held for what their senders cannot clear, and whom Hide
    /// told of each (`held_letters.rs`).
    held_letters: held_letters::HeldLetterNotes,
    /// The lines owed to agents a heal resumed after their work was cut
    /// (`heal_letters.rs`); session-only.
    heal_letters: heal_letters::HealLetters,
    /// Each delegated child's block, and the note its parent is owed
    /// (`blocked_children.rs`); session-only.
    blocked_children: blocked_children::BlockedChildren,
    /// What the last pass told parents of their children's ends
    /// (`child_ends.rs`); session-only, re-read from rows and the ledger.
    child_ends: child_ends::ChildEnds,
    /// What this core saw of each registration's own agent in its pane
    /// (`seen_agents.rs`): delivery records it, the end of a registration and
    /// a parent's hearing of its child's end read it.
    seen_agents: seen_agents::SeenAgents,
    /// Hide's own notices as one cell per subject, and what each agent saw
    /// of them (`status_cells.rs`).
    status_cells: status_cells::StatusCells,
    /// Panes with a Reopen running or just refused, until the pane connects,
    /// leaves, or stops showing a connection chip (B29). One entry per pane,
    /// so a second press while one runs starts nothing.
    pane_reopens: HashMap<String, crate::model::PaneReopenSnapshot>,
    /// Failed panes whose operator-requested Retry is currently running on a
    /// worker thread, so a duplicate click starts nothing twice.
    failed_pane_retries: HashSet<String>,
    /// Pane-local error from the last failed operator Retry, shown on the pane
    /// body instead of a global banner.
    failed_pane_retry_errors: HashMap<String, String>,
    /// Each machine's sessions that wear, or wore, the update badge, until
    /// they connect or end (`sidebar::update_badged_sessions`): one entry per
    /// open pane at most.
    update_badges: HashMap<String, std::collections::BTreeSet<String>>,
    fork_sequence: u64,
    /// The machine's TCP listeners, refreshed on their own window by the
    /// session-sync coordinator. Held here rather than in the snapshot because
    /// what the shell renders is the per-pane attribution, not the raw list.
    listening_ports: crate::model::ListeningPortsSnapshot,
    /// Every open repository's worktrees, refreshed by repository and the engine
    /// topology changes on the session-sync coordinator. Held here rather than
    /// in the snapshot because the shell renders the checkout rows these
    /// produce, not the raw list.
    worktree_catalog: crate::model::WorktreeCatalogSnapshot,
    /// Each repository's worktree paths as the catalog lists them, which a
    /// created tab's clamp reads through the newest path index on every
    /// session (`session.rs`, `CreatedTabClamp`).
    local_worktree_paths: Arc<Vec<Vec<String>>>,
    /// Every open repository's pull requests, from the operator's own `gh`.
    github: crate::model::GithubSnapshot,
    /// Measurements for the focused project's worktrees. The reader updates
    /// this only while Git is visible or after an explicit refresh.
    disk_usage: Vec<crate::model::DiskUsageSnapshot>,
    /// One counter per local git project, keyed by its navigator path. Opening
    /// the Git section or explicitly refreshing GitHub advances the target
    /// project counter; equal generations reuse the cached answer indefinitely.
    github_generations: HashMap<String, u64>,
    worktree_project_generations: HashMap<String, u64>,
    /// The last turn an agent ended in each checkout, by project path and
    /// checkout path (`worktrees::WorktreeProjectRequest::turn_ends`).
    worktree_turn_ends: HashMap<String, BTreeMap<String, u64>>,
    /// This machine's panes whose agent was working at the last scope
    /// refresh: one that stops has the checkout it is in read again, since
    /// Git's watch does not see an edit left unstaged (PRD
    /// project-panel-results D-21, B17).
    turn_working_panes: HashSet<String>,
    /// Each local project's seven days of spends as the ledger worker last
    /// built them; `publish_project_tasks` makes the frame's tasks from them.
    ledger_spends: Option<Arc<Vec<crate::usage_ledger::project_cost::ProjectCost>>>,
    /// Every session's seven days as the ledger worker last built them;
    /// `publish_bot_weeks` makes the bots' weeks from them.
    ledger_sessions: Option<Arc<crate::usage_ledger::project_cost::SessionWeeks>>,
    /// Desk's threads section the bots' weeks were last built with, so a new
    /// thread or reply rebuilds them (`refresh_bot_weeks`).
    bot_weeks_threads: Option<Arc<crate::model::DeskThreadsSection>>,
    /// The projects whose last task build crossed a cap, so the crossing is
    /// logged once (`project_tasks_capacity`).
    tasks_capped: HashSet<String>,
    /// Each local project's last task build and what it read
    /// (`publish_project_tasks`).
    tasks_built: HashMap<String, project_tasks::TasksBuilt>,
    /// The agent scopes' input generation the tasks last followed.
    tasks_scope_input: u64,
    /// Where each local project is in the re-read cycle: five minutes after a
    /// good answer, sooner after a failed read (`reread_stale_github`).
    github_clock: HashMap<String, projects::GithubClock>,
    /// Projects a screen named with `github_request` or `overview_refresh`;
    /// they are read before the others when the count passes the limit.
    github_wanted: HashSet<String>,
    /// Each pull request address a session printed that set off a read, or
    /// waits for an unanswered one (`read_sighted_pull_requests`), so it sets
    /// off one read while it is recent and none after.
    github_sighted: HashMap<(String, u64), projects::Sighted>,
    /// Projects an answer arrived for since the clock last looked, each with
    /// how that read ended; the next wake starts their wait.
    github_answered: HashMap<String, crate::model::GithubReadOutcome>,
    /// The remotes each read project's repository had when the clock last
    /// looked (`Runtime::github_remotes_moved`).
    github_remotes: HashMap<String, Vec<String>>,
    /// The generation each project was last answered for: the reader returns
    /// its cached entry for every project in a request, and only a moved
    /// generation is a read.
    github_read_generation: HashMap<String, u64>,
    /// Local projects whose first read has been answered, with or without a
    /// result; until then a project without an answer is loading.
    github_settled: HashSet<String>,
    /// Pull requests whose Merge Hide just saw GitHub accept, as (project
    /// root, number) with the time it was seen: the list reads them as merged at once, since GitHub's
    /// own list can still answer open (merge state unknown) for a moment
    /// after its own merge. An entry leaves when a read shows the pull
    /// request merged or closed, or no longer lists it.
    merged_here: HashMap<(String, u32), u64>,
    /// The number of local Git projects past their hosts' project limits last
    /// stated, so a count is logged once rather than on every wake.
    github_over_limit: usize,
    /// Projects the advisory poll saw change and the full read has not been
    /// asked for yet (`Runtime::ask_polled_changes`); at most one per read
    /// project.
    github_polled: BTreeSet<String>,
    /// The count past `POLL_PROJECT_LIMIT` last stated, so it is logged once
    /// when it changes rather than on every wake.
    github_poll_over_limit: usize,
    /// Where the last answer is kept across a restart; absent in a runtime
    /// that has no state folder to keep it in.
    github_store: Option<crate::github_store::GithubStore>,
    /// The registered code hosts every project's repository is matched
    /// against; a test registers its own units here.
    pub(crate) code_hosts: crate::code_host::CodeHosts,
    /// Bumped when visible Git rows must be measured again: section opening,
    /// explicit refresh, and opening the delete confirmation.
    disk_generation: u64,
    /// The Projects tab's disk sweep, per machine (`disk_sweep.rs`).
    disk_sweeps: disk_sweep::Sweeps,
    cleanup: Option<crate::worktree_cleanup::CleanupSnapshot>,
    /// The node whose session last carried `cleanup`, so a cleanup that
    /// replaces it on another project also leaves that node's rows.
    cleanup_published_node: Option<String>,
    next_cleanup_id: u64,
    /// The id of the cleanup worker that is running, if one is. While it is,
    /// no other review starts and the snapshot cannot be dismissed, so two
    /// workers never overlap however the sheet is opened and closed.
    cleanup_worker: Option<u64>,
    /// Heads a disk cleanup review proved merged by asking GitHub by branch,
    /// by project (its node, `None` for this machine, its root and the
    /// default branch judged against), which the sidebar's landed mark
    /// joins to the pull request list so the two never disagree (PRD
    /// git-freshness B17). A merged head stays merged; at most
    /// `REVIEW_PROOF_LIMIT` per project.
    pub(super) review_merge_proofs: BTreeMap<(Option<String>, String, String), BTreeSet<String>>,
    /// Bumped when the worktree list itself is known to have changed through a
    /// manual refresh, a refused removal, or an observed engine worktree event.
    worktree_generation: u64,
    /// Local worktree removals settled so far. A catalog read carries the
    /// count it started under, so the core can tell a read that began before
    /// a removal from one that began after it.
    worktree_removals: u64,
    /// What the stored worktree catalog of this machine answers.
    worktrees_answered: Option<crate::worktrees::WorktreeRequest>,
    /// The reads of worktrees a command waits for, at most one a machine:
    /// what is asked later holds what was asked before.
    awaited_worktrees: Vec<crate::worktree_command::WorktreesRead>,
    /// Checkouts a settled removal dropped from the catalog, with the count
    /// that dropped them. A read that started earlier still lists them; a
    /// read that started later retires the entry.
    removed_worktrees: Vec<(u64, String)>,
    /// Identifies one delete handshake across core, the engine and the shell.
    /// A repeated callback for an older request cannot authorize a newer one.
    next_worktree_removal_id: u64,
    /// The removal, by id, of a linked worktree whose folder is gone and that
    /// Git no longer lists: there is nothing for Git to remove, so it closes
    /// the panes that keep the row and finishes without asking the host.
    unlisted_worktree_removal: Option<u64>,
    /// Registered projects whose panes a `Remove project…` is closing on a
    /// worker thread. The registration is only removed once the worker
    /// reports the engine's confirmation, so a repeat for the same project while
    /// that runs is a quiet no-op rather than a second round of closes.
    workspace_removals_in_flight: HashSet<String>,
    /// Gone linked worktrees of this machine whose panes a close was started
    /// for, by checkout path: one close per sighting, forgotten once the row
    /// no longer stands gone with panes (`gone_worktrees.rs`).
    gone_worktree_closes: BTreeSet<String>,
    next_task_operation_id: u64,
    next_repository_clone_id: u64,
    /// The clone `snapshot.repository_clone` reports, while its worker runs.
    repository_clone_job: Option<clone::CloneJob>,
    /// The sign-in of a new account in the `account_sign_in` slot.
    account_sign_in_job: Option<account_sign_in::SignInJob>,
    account_added: Option<account_sign_in::AddedAccount>,
    next_ssh_hosts_id: u64,
    /// The listing `status.ssh_hosts` reports as loading, while its worker runs.
    ssh_hosts_job: Option<ssh_hosts::SshHostsJob>,
    /// The operator's agent definition files as last read; `None` until the
    /// daemon hands the first read in at its start (`agent_definitions`).
    agent_definitions: Option<agent_definitions::AgentDefinitions>,
    /// Set when the devices this core dials run on its own engine, which
    /// the daemon says at its start (`own_devices`).
    own_devices: Option<own_devices::OwnDevices>,
    machine_profiles_job: Option<machine_profiles::MachineProfilesJob>,
    /// Where each ssh config Host the first-run step listed leads, as
    /// `user@host:port`, by alias.
    ssh_host_endpoints: BTreeMap<String, String>,
    /// The connection attempt each first-run Connect started, by device and
    /// generation: the only sign-ins the step ends as it goes away, never
    /// one the device row or another screen started. At most one per device.
    first_run_attempts: BTreeMap<String, u64>,
    /// The checkout a purpose receipt belongs to. A remote checkout lives in
    /// `status.remote[].session`, not the local navigator, so the operation
    /// carries this target separately from its shell-facing receipt.
    purpose_operation_target: Option<PurposeOperationTarget>,
    /// Creation purpose writes registered after the engine confirms the checkout
    /// but before the token request starts. This closes the event-ordering
    /// window where the mirror could observe the token before the task worker
    /// reports whether Git accepted it.
    created_purpose_writes_in_flight: HashMap<String, String>,
    /// Creation values whose token write succeeded but whose Git mirror and
    /// compensating token clear both failed. Kept only for this process so the
    /// row shows its fallback until the user tries Set purpose again.
    unconfirmed_created_purposes: HashMap<String, String>,
    next_explorer_operation_id: u64,
    explorer_queue: VecDeque<WaitingExplorerChange>,
    delta: snapshot_delta::DeltaState,
    /// Usage publications have their own wire revision, independent of navigation.
    usage_edit: u64,
    agent_scope_cache: crate::agent_state::ScopeCache,
    /// Each Workspace's presentation; present only in a shell that draws
    /// separate Agent and View areas (`CoreOptions::workspace_views_path`).
    workspace_views: Option<WorkspaceViewStore>,
    workspace_actions: VecDeque<workspace_control::RecordedAction>,
    browser_pages: HashMap<(String, String, String), workspace_control::ReportedBrowserPage>,
    /// The folders a test made for this runtime, its state file's and its
    /// fixtures'. Each is new, so nothing an earlier test process left can be
    /// read, and each goes with the runtime. Declared last so it is dropped
    /// after everything that may hold a file in it.
    #[cfg(test)]
    test_dirs: Vec<tempfile::TempDir>,
}

#[derive(Clone)]
pub(crate) struct RuntimeWorkerContext {
    runtime: Weak<Mutex<Runtime>>,
    notifier: ChangeNotifier,
}

impl Runtime {
    pub fn new(
        options: CoreOptions,
        environment: environment::EnvironmentReport,
        own_node: Arc<dyn crate::node_access::NodeLink>,
        devices: Arc<dyn DeviceConnector>,
    ) -> Self {
        let state_path = PathBuf::from(&options.app_state_path);
        let delivery_path =
            hide_kit::layout::delivery_store(state_path.parent().unwrap_or(Path::new(".")));
        let delivery_ledger = crate::delivery::ledger::recover(&delivery_path)
            .map(Arc::new)
            .map_err(|error| {
                crate::diagnostic!(serde_json::json!({
                    "component":"delivery","kind":"ledger.load_failed",
                    "code":error.code(),"persistence":error.diagnostic(),
                }));
                error.code().to_owned()
            });
        let (host_helper_root, host_cli_dir) = Self::helper_places_from(&options);
        let mut snapshot = Snapshot::initial(&options);
        if let Ok(ledger) = &delivery_ledger {
            snapshot.delivery_watches = ledger.watches.iter().map(|watch| watch.view()).collect();
            snapshot.overview_graph =
                crate::model::OverviewGraphSnapshot::from_ledger(ledger, unix_milliseconds());
        }
        snapshot.status.environment = environment.statuses;
        let (ui_state, pane_terminal_sizes, disposition) = persistence::load(&state_path);
        let local_issues_path = options.local_issues_path.as_ref().map(PathBuf::from);
        snapshot.ui_state = ui_state;
        let todo_day = todos::day_start(snapshot.ui_state.task_board, unix_milliseconds());
        snapshot.navigator.sleeping_sessions = snapshot.ui_state.agent_sleep.dormant_snapshots();
        snapshot.navigator.archived_sessions =
            snapshot.ui_state.session_archive.snapshots(&|_| None);
        let shortcuts_imported = options
            .shortcut_import_path
            .as_deref()
            .is_some_and(|source| import_native_app_shortcuts(&mut snapshot, Path::new(source)));
        snapshot.navigator.devices = workspace::devices(
            &options.node_id,
            options.machine_name.as_deref(),
            &snapshot.ui_state,
        );
        // This machine's row names the root a device consent would name, so
        // the add form can show it before the first device exists.
        if let Some(local) = snapshot
            .navigator
            .devices
            .iter_mut()
            .find(|device| options.node_id == device.id)
        {
            local.host.helper_root = Some(host_helper_root.clone());
            local.host.cli_dir = Some(host_cli_dir.clone());
            local.host.windows_drives = options.windows_drives.clone();
        }
        snapshot.navigator.focused_device_id = Some(
            snapshot
                .ui_state
                .focused_device_id
                .clone()
                .unwrap_or_else(|| options.node_id.to_string()),
        );
        snapshot.navigator.focused_checkout_id = snapshot.ui_state.focused_checkout_id.clone();
        // Built before any lock exists, so the own node is asked here.
        let wanted = workspace::PathIndex::wanted(
            &options.node_id,
            &snapshot.ui_state.workspace_registrations,
            &[],
            &crate::model::WorktreeCatalogSnapshot::default(),
        );
        let catalog_paths = Arc::new(
            workspace::PathIndex::ask(own_node.as_ref(), wanted).unwrap_or_else(|error| {
                crate::diagnostic!(serde_json::json!({
                    "component": "workspace_catalog",
                    "kind": "catalog.path_facts_failed",
                    "message": error,
                }));
                workspace::PathIndex::default()
            }),
        );
        snapshot.navigator.workspaces = workspace::build_catalog(
            &options.node_id,
            &snapshot.ui_state.workspace_registrations,
            &[],
            &crate::model::WorktreeCatalogSnapshot::default(),
            &catalog_paths,
        );
        crate::project_settings::apply_names(
            &snapshot.ui_state.project_settings,
            &mut snapshot.navigator.workspaces,
        );
        crate::project_settings::apply_start_bases(
            &snapshot.ui_state.project_settings,
            &snapshot.ui_state.project_base_branches,
            &mut snapshot.navigator.workspaces,
        );
        let diagnostics: Vec<(&str, &str)> = match &disposition {
            persistence::LoadDisposition::Loaded => Vec::new(),
            persistence::LoadDisposition::Unrecognized(fields) => fields
                .iter()
                .map(|field| match field {
                    persistence::UnrecognizedField::Theme => (
                        "ui_state.theme_unknown",
                        "The stored theme was not recognized; Dark was used",
                    ),
                    persistence::UnrecognizedField::ColorTheme => (
                        "ui_state.color_theme_unknown",
                        "The stored color theme was not recognized; Hide was used",
                    ),
                    persistence::UnrecognizedField::LinkOpen => (
                        "ui_state.link_open_unknown",
                        "The stored link opening choice was not recognized; Hide was used",
                    ),
                    persistence::UnrecognizedField::AgentLogoMode => (
                        "ui_state.agent_logo_mode_unknown",
                        "The stored agent logo mode was not recognized; hidden was used",
                    ),
                    persistence::UnrecognizedField::PaneTurnRowMode => (
                        "ui_state.pane_turn_row_mode_unknown",
                        "The stored pane turn row mode was not recognized; one line was used",
                    ),
                    persistence::UnrecognizedField::SidebarLens => (
                        "ui_state.sidebar_lens_unknown",
                        "The stored sidebar lens or task view was not recognized; the projects, by state, were used",
                    ),
                    persistence::UnrecognizedField::SidebarProject => (
                        "ui_state.sidebar_project_unknown",
                        "The stored sidebar project was not recognized; every project was used",
                    ),
                    persistence::UnrecognizedField::SidebarSections => (
                        "ui_state.sidebar_sections_unknown",
                        "Some of the sidebar's section choices were not recognized; the rest loaded",
                    ),
                    persistence::UnrecognizedField::Practice => (
                        "ui_state.practice_unknown",
                        "Some of the stored practice progress was not recognized; the rest loaded",
                    ),
                    persistence::UnrecognizedField::Detail => (
                        "ui_state.detail_unknown",
                        "The stored 보기 slot was not recognized; it loaded empty",
                    ),
                    persistence::UnrecognizedField::OverviewGraph => (
                        "ui_state.overview_graph_unknown",
                        "Some of the Overview map's stored choices were not recognized; the rest loaded",
                    ),
                    persistence::UnrecognizedField::Waits => (
                        "ui_state.waits_unknown",
                        "Some of the agents' stored waits were not recognized; the rest loaded",
                    ),
                    persistence::UnrecognizedField::ConductorSettings => (
                        "ui_state.conductor_settings_unknown",
                        "The stored Settings > Mission was not recognized; the defaults were used",
                    ),
                    persistence::UnrecognizedField::AgentPermissions => (
                        "ui_state.agent_permissions_unknown",
                        "An agent's stored permission choice was not recognized; it asks each time",
                    ),
                })
                .collect(),
            persistence::LoadDisposition::Missing => vec![(
                "ui_state.missing",
                "UI state was not found; safe defaults were loaded",
            )],
            persistence::LoadDisposition::Unread { message, .. } => {
                vec![("ui_state.unread", message)]
            }
        };
        let state_set_aside = matches!(
            disposition,
            persistence::LoadDisposition::Unread {
                set_aside: true,
                ..
            }
        );
        for (kind, message) in diagnostics {
            crate::diagnostic!(serde_json::json!({
                "component": "ui_state",
                "kind": kind,
                "message": message,
                "fallback": "defaults"
            }));
            snapshot.status.diagnostics.push(DiagnosticSnapshot {
                kind: kind.to_owned(),
                message: message.to_owned(),
                occurred_at: unix_milliseconds(),
            });
        }
        if snapshot
            .ui_state
            .interface_language
            .as_ref()
            .is_some_and(|value| {
                serde_json::from_value::<crate::model::InterfaceLanguage>(value.clone()).is_err()
            })
        {
            let kind = "ui_state.interface_language_invalid";
            let message = "The stored interface language is invalid; English is used and the value is retained";
            crate::diagnostic!(serde_json::json!({
                "component": "ui_state", "kind": kind, "fallback": "en"
            }));
            snapshot.status.diagnostics.push(DiagnosticSnapshot {
                kind: kind.to_owned(),
                message: message.to_owned(),
                occurred_at: unix_milliseconds(),
            });
        }
        // A stored width the drag could not have produced (a hand-edited
        // store) is not drawn; the sidebar opens at its default.
        if !crate::model::sidebar_width_fits(snapshot.ui_state.sidebar_width) {
            let message = format!(
                "Stored sidebar width {} is outside {}..={}; the default was used",
                snapshot.ui_state.sidebar_width,
                crate::model::SIDEBAR_WIDTH_MIN,
                crate::model::SIDEBAR_WIDTH_MAX
            );
            crate::diagnostic!(serde_json::json!({
                "component": "ui_state",
                "kind": "ui_state.sidebar_width_out_of_range",
                "message": message,
            }));
            snapshot.status.diagnostics.push(DiagnosticSnapshot {
                kind: "ui_state.sidebar_width_out_of_range".to_owned(),
                message,
                occurred_at: unix_milliseconds(),
            });
            snapshot.ui_state.sidebar_width = crate::model::default_sidebar_width();
        }
        // The same for a stored terminal size the slider could not have set.
        if !crate::model::terminal_font_size_fits(snapshot.ui_state.terminal_font_size) {
            let message = format!(
                "Stored terminal font size {} is outside {}..={}; the default was used",
                snapshot.ui_state.terminal_font_size,
                crate::model::TERMINAL_FONT_SIZE_MIN,
                crate::model::TERMINAL_FONT_SIZE_MAX
            );
            crate::diagnostic!(serde_json::json!({
                "component": "ui_state",
                "kind": "ui_state.terminal_font_size_out_of_range",
                "message": message,
            }));
            snapshot.status.diagnostics.push(DiagnosticSnapshot {
                kind: "ui_state.terminal_font_size_out_of_range".to_owned(),
                message,
                occurred_at: unix_milliseconds(),
            });
            snapshot.ui_state.terminal_font_size = crate::model::default_terminal_font_size();
        }
        // And a stored terminal font name the field could not have sent.
        if !crate::model::terminal_font_family_fits(&snapshot.ui_state.terminal_font_family) {
            let message = format!(
                "Stored terminal font name of {} characters is not trimmed, longer than {} or holds a control character; the default font was used",
                snapshot.ui_state.terminal_font_family.chars().count(),
                crate::model::TERMINAL_FONT_FAMILY_MAX_CHARS
            );
            crate::diagnostic!(serde_json::json!({
                "component": "ui_state",
                "kind": "ui_state.terminal_font_family_invalid",
                "message": message,
            }));
            snapshot.status.diagnostics.push(DiagnosticSnapshot {
                kind: "ui_state.terminal_font_family_invalid".to_owned(),
                message,
                occurred_at: unix_milliseconds(),
            });
            snapshot.ui_state.terminal_font_family = String::new();
        }
        let workspace_views = options.workspace_views_path.as_ref().map(|path| {
            let (store, diagnostics) = WorkspaceViewStore::open(
                PathBuf::from(path),
                (
                    snapshot.ui_state.right_panel_visible,
                    snapshot.ui_state.right_panel_section,
                ),
            );
            for (kind, message) in diagnostics {
                crate::diagnostic!(serde_json::json!({
                    "component": "workspace_views",
                    "kind": kind,
                    "message": message,
                    "fallback": if kind == "workspace_views.unreadable" { "defaults" } else { "none" }
                }));
                snapshot.status.diagnostics.push(DiagnosticSnapshot {
                    kind: kind.to_owned(),
                    message,
                    occurred_at: unix_milliseconds(),
                });
            }
            store
        });
        let front_device = snapshot.navigator.focused_device_id.clone();
        let letter_index = Arc::new(
            delivery_ledger
                .as_ref()
                .map(|ledger| crate::delivery::correspondence::Correspondence::of(ledger))
                .unwrap_or_default(),
        );
        let mut runtime = Self {
            snapshot,
            letter_index,
            hide_started: delivery_ledger
                .as_ref()
                .map(|ledger| crate::coordination::started::hide_started(ledger))
                .unwrap_or_default(),
            delivery_ledger,
            delivery_client: None,
            delivery_observations: HashMap::new(),
            human_turns_settling: Arc::default(),
            human_turns_laid: HashMap::new(),
            human_turns_declared: HashMap::new(),
            delivery_observe_generation: 0,
            view_feedback: view_feedback::FeedbackRuntime::default(),
            view_sessions: view_sessions::ViewSessions::default(),
            composer_marks: Vec::new(),
            delivery_input_traced: HashMap::new(),
            composer_store: None,
            missions: missions::MissionRuntime::default(),
            plans: plans::PlanRuntime::default(),
            session_names: Default::default(),
            composer_checks: Vec::new(),
            composer_checks_store: None,
            delivery_overflow: HashSet::new(),
            delivery_connected: HashSet::new(),
            delivery_panes: HashMap::new(),
            registrations_gone: std::collections::BTreeMap::new(),
            registered_panes: delivery::RegisteredPanes::default(),
            registration_rebinds: std::collections::BTreeMap::new(),
            registration_successions: std::collections::BTreeMap::new(),
            observed_registrations: std::collections::BTreeMap::new(),
            observed_registrations_deferred: false,
            archive_deletes_sent: HashSet::new(),
            archive_retention_sent: Arc::default(),
            recorded_pulls: Default::default(),
            pulls_over_cap: HashSet::new(),
            archive_registration_waits: HashMap::new(),
            node: options.node_id.clone(),
            machine_name: options.machine_name.clone(),
            windows_drives: options.windows_drives.clone(),
            device_machine_ids: HashMap::new(),
            device_names_saving: BTreeMap::new(),
            device_naming_round: 0,
            device_machine_bound: HashSet::new(),
            unresolved_machine_lineage: HashSet::new(),
            file_roots: None,
            state_path,
            home_real: environment
                .home_path
                .as_deref()
                .and_then(|home| hide_platform::fs::identity::canonical(home).ok()),
            home_path: environment.home_path,
            codex_home: environment.codex_home,
            remote_connections: HashMap::new(),
            inbound_arrivals: HashMap::new(),
            retired_remote_syncs: Vec::new(),
            remote_device_tests: HashMap::new(),
            device_switches: HashMap::new(),
            device_switch_saving: HashMap::new(),
            device_not_carried: HashMap::new(),
            device_switch_steps: HashMap::new(),
            device_hosts: HashMap::new(),
            device_host_retries: HashMap::new(),
            device_attempts: HashMap::new(),
            device_wake_pending: HashSet::new(),
            last_sign_in_question: 0,
            last_host_generation: 0,
            changes_published_key: None,
            checkout_header: checkout_git::State::default(),
            fetch: fetch::State::default(),
            device_raw_sessions: HashMap::new(),
            device_facts: HashMap::new(),
            device_homes: HashMap::new(),
            device_recent_tabs: HashMap::new(),
            device_worktrees: HashMap::new(),
            device_ports: HashMap::new(),
            device_disk: HashMap::new(),
            device_github: HashMap::new(),
            device_github_reads: HashMap::new(),
            device_github_read_generation: HashMap::new(),
            device_github_over_limit: HashMap::new(),
            mission_folder_reads: Vec::new(),
            own_node,
            devices,
            document_places: HashMap::new(),
            document_saves: HashMap::new(),
            document_opens: HashMap::new(),
            next_document_generation: 0,
            host_helper_root,
            host_cli_dir,
            live: None,
            remote_controls: HashMap::new(),
            remote_file_transports: HashMap::new(),
            remote_control_requests: VecDeque::new(),
            remote_operations: HashMap::new(),
            remote_connection_generations: HashMap::new(),
            remote_tab_creations_in_flight: HashSet::new(),
            registration_terminals: VecDeque::new(),
            terminals: Arc::new(terminal::NoTerminals),
            import_held: Arc::default(),
            terminal_states: HashMap::new(),
            terminal_attach_requested: HashSet::new(),
            terminal_intents: terminal::TerminalIntents::default(),
            input_gate: Arc::default(),
            next_remote_file_generation: 0,
            attachment: None,
            attachment_rejection: None,
            attachment_worker: None,
            terminal_sizes: pane_terminal_sizes.into_iter().collect(),
            tab_cells: HashMap::new(),
            relocation_retries_looked_ms: 0,
            floor_reports: pane_floor::FloorReports::default(),
            pane_relocations_in_flight: BTreeMap::new(),
            spawn_groups: spawn_group::SpawnGroups::default(),
            pane_hook_tokens: BTreeMap::new(),
            hook_diagnosis: None,
            device_hook_diagnoses: BTreeMap::new(),
            kit_states: BTreeMap::new(),
            unknown_kit_agents: BTreeSet::new(),
            unknown_kit_agents_limit_reported: false,
            local_kit_pending: None,
            first_run_apply: None,
            herdr_import: herdr_import::Import::default(),
            desk: desk::Desk::default(),
            agent_commands: Default::default(),
            access: access::AccessRuntime::default(),
            automations: automations::AutomationsRuntime::default(),
            local_kit_next_status: None,
            local_kit_check_requested: false,
            local_kit_running: false,
            codex_capability_checked_at: BTreeMap::new(),
            device_kit_pending: BTreeMap::new(),
            stores: kit_store::Stores::default(),
            store_runs: store_cli::StoreRuns::default(),
            start_passes: BTreeMap::new(),
            device_first_run_choice: BTreeMap::new(),
            device_kit_running: BTreeSet::new(),
            codex_daemon_off_running: BTreeMap::new(),
            codex_daemon_off_runs: 0,
            device_kit_removals: BTreeMap::new(),
            device_kit_removing: BTreeSet::new(),
            ai_settings: None,
            pending_ai_settings_save: None,
            peer_told: BTreeMap::new(),
            ai_observing: false,
            ai_start_observing: false,
            ai_reads: 0,
            ai_catalog_read_asked: None,
            background_ai_providers: Vec::new(),
            usage_window_visible: false,
            usage_phone_shown: false,
            usage_ledger_client: None,
            ledger_own: crate::usage_ledger::worker::Own::default(),
            usage_popover_open: false,
            usage_popover_open_generation: 0,
            usage_limits: Arc::new(hide_ai::UsageLimits::new()),
            ai_profiles: Arc::default(),
            ai_usage: crate::usage_ledger::ai_usage::AiUsageQueue::new(),
            product_analytics: None,
            screen_answers: None,
            device_connect_analytics: device_analytics::Attempts::default(),
            usage_pause_announced: false,
            recent_visible_tabs: Vec::new(),
            pane_viewing: pane_viewing::PaneViewing::default(),
            pending_tab_rename: None,
            panes_closing: HashSet::new(),
            tree_closes: Vec::new(),
            next_tree_close_id: 0,
            tree_reopen_captures: Vec::new(),
            tree_reopen: None,
            reopen_continuations: Vec::new(),
            reopen_settled: std::collections::BTreeSet::new(),
            recent_closed: VecDeque::new(),
            close_capture_order: VecDeque::new(),
            close_operations: HashMap::new(),
            close_status_checks_in_flight: HashSet::new(),
            dormant_status_check: None,
            unowned_dormant_listing: None,
            pane_operations: HashMap::new(),
            confirmed_pane_layout_signatures: HashMap::new(),
            op_timings: op_timing::OpTimings::default(),
            input_requests: terminal_input::InputRequests::default(),
            drawn_closes: HashMap::new(),
            confirmed_layouts: HashMap::new(),
            close_line_places: HashMap::new(),
            ingesting_session: false,
            pumping_geometry: false,
            provisional_tabs: Vec::new(),
            read_ahead: read_ahead::ReadAhead::default(),
            recent_closed_sequence: 0,
            reopen_in_flight: None,
            reopen_after_close: None,
            live_generation: 0,
            created_tab_checkouts: BTreeMap::new(),
            created_device_tabs: BTreeMap::new(),
            republish_waker: None,
            #[cfg(test)]
            republish_requested: false,
            birth_clock: Arc::new(Instant::now),
            next_async_operation_id: 0,
            workspace_creations_in_flight: HashSet::new(),
            guests_resumed: false,
            project_opens: project_open::ProjectOpens::default(),
            row_registrations: HashMap::new(),
            row_registration_generation: 0,
            editor_documents: HashMap::new(),
            archive_documents: HashMap::new(),
            session_catalog_rows: Vec::new(),
            memory_sessions_load_in_flight: false,
            memory_sessions_load_pending: false,
            memory_sessions_load_generation: 0,
            archive_detail_load_generation: 0,
            links_work: links::LinksWork::default(),
            asks_answer: Default::default(),
            turn_answer_work: Default::default(),
            session_thread: session_thread::ThreadWork::default(),
            thread_cards: desk::thread_cards::ThreadCards::default(),
            input_queue: input_queue::InputQueueWork::default(),
            leftovers: leftover::Leftovers::default(),
            backlog_work: backlog::BacklogWork::default(),
            issue_detail_work: issues::IssueDetailWork::default(),
            work_clock_minute: 0,
            todo_day,
            todo_runs: todos::TodoRuns::default(),
            memory_work: Default::default(),
            project_memory: Default::default(),
            suggestions_work: Default::default(),
            base_push_work: Default::default(),
            editor_tab_history: Vec::new(),
            worker_context: None,
            agent_profile_busy: false,
            profile_holds: Arc::default(),
            reported_accounts: BTreeMap::new(),
            reported_edit: 0,
            wrapper_folders: BTreeMap::new(),
            pending_session_resolutions: BTreeMap::new(),
            failed_session_resolutions: BTreeMap::new(),
            pending_revisit: BTreeMap::new(),
            delivery_holds: Default::default(),
            letters_waiting: BTreeMap::new(),
            session_window_deadline_unix_ms: 0,
            #[cfg(test)]
            pane_header_derivations: 0,
            state_save_pending: false,
            state_save_active: false,
            state_save_worker: None,
            after_state_save: Vec::new(),
            project_settings_pending: BTreeMap::new(),
            guardrails: guardrails::GuardrailsWork::default(),
            system_language: None,
            agent_worked_at_unix_ms: 0,
            look: look::LookInputs::restored(front_device),
            read_look: Default::default(),
            local_read_connection: crate::agent_state::ReadConnection::new(read_mark(0)),
            remote_read_connections: BTreeMap::new(),
            read_marks_made: 1,
            visible_tab_ids: BTreeMap::new(),
            tab_focus_requests: Vec::new(),
            engine_tab_moves_read: None,
            engine_active_tabs_seen: BTreeSet::new(),
            engine_focused_tab_seen: None,
            engine_tab_focus_seen: None,
            pending_pane_focus: None,
            pane_focus_in_flight: None,
            control_lane: ControlLane::default(),
            last_view_intent_serial: 0,
            next_pane_focus_serial: 0,
            restore_hint_pending: true,
            last_session_spaces: Vec::new(),
            ui_attached: true,
            state_set_aside,
            unseen_laid_generation: 0,
            label_overlay: Default::default(),
            agents_in_background: Default::default(),
            hook_facts: Default::default(),
            turns: Default::default(),
            local_hook_tokens: BTreeMap::new(),
            label_services: None,
            pull_request_times: Default::default(),
            request_view_observed: false,
            pending_checks_read_at: None,
            checks_memory: Default::default(),
            issue_tokens: Default::default(),
            issue_candidates: Default::default(),
            issue_write_pending: None,
            unconfirmed_issue_tokens: BTreeMap::new(),
            unconfirmed_node_issue_tokens: BTreeMap::new(),
            invalid_links: Default::default(),
            local_issues: match &local_issues_path {
                Some(path) => crate::local_issues::load(path),
                None => Ok(crate::local_issues::LocalIssueStore::default()),
            },
            local_issues_path,
            local_issues_save_pending: false,
            local_issues_save_active: false,
            local_issue_links: BTreeMap::new(),
            github_search: issues::GithubSearchWork::default(),
            pr_link_checkout: None,
            task_agent_launch: None,
            start_prompts: BTreeSet::new(),
            group_start: None,
            task_start_focus: None,
            group_start_saves: Vec::new(),
            pane_moves: BTreeMap::new(),
            pane_move_saves: Vec::new(),
            pane_move_preview: Default::default(),
            task_pane_shell: None,
            home_retiring: HashSet::new(),
            home_settling: HashSet::new(),
            last_accepted_catalog: None,
            catalog_paths,
            catalog_from_coordinator: false,
            checkout_tab_order: BTreeMap::new(),
            engine_workspace_tab_order: BTreeMap::new(),
            engine_worktrees: BTreeMap::new(),
            pending_tab_move: BTreeMap::new(),
            next_tab_move_generation: 0,
            unresolved_active_tabs: BTreeSet::new(),
            forks_in_flight: HashMap::new(),
            fork_focus: None,
            agent_sleep_next_decision_unix_ms: 0,
            node_sleep_next_decision_unix_ms: HashMap::new(),
            node_sleep_shown_tabs: HashMap::new(),
            agent_sleep_backoff: HashMap::new(),
            agent_switches: HashMap::new(),
            auto_switch_tried: HashMap::new(),
            memory_pressure: HashMap::new(),
            agent_wake_started: HashMap::new(),
            letter_wakes: Default::default(),
            core_letters: Default::default(),
            held_letters: Default::default(),
            heal_letters: Default::default(),
            blocked_children: Default::default(),
            child_ends: Default::default(),
            seen_agents: Default::default(),
            status_cells: Default::default(),
            pane_reopens: HashMap::new(),
            failed_pane_retries: HashSet::new(),
            failed_pane_retry_errors: HashMap::new(),
            update_badges: HashMap::new(),
            fork_sequence: 0,
            listening_ports: crate::model::ListeningPortsSnapshot::default(),
            worktree_catalog: crate::model::WorktreeCatalogSnapshot::default(),
            local_worktree_paths: Arc::default(),
            github: crate::model::GithubSnapshot::default(),
            disk_usage: Vec::new(),
            github_generations: HashMap::new(),
            worktree_project_generations: HashMap::new(),
            worktree_turn_ends: HashMap::new(),
            turn_working_panes: HashSet::new(),
            ledger_spends: None,
            ledger_sessions: None,
            bot_weeks_threads: None,
            tasks_capped: HashSet::new(),
            tasks_built: HashMap::new(),
            tasks_scope_input: 0,
            github_clock: HashMap::new(),
            github_wanted: HashSet::new(),
            github_sighted: HashMap::new(),
            github_answered: HashMap::new(),
            github_remotes: HashMap::new(),
            github_read_generation: HashMap::new(),
            github_settled: HashSet::new(),
            merged_here: HashMap::new(),
            github_over_limit: 0,
            github_polled: BTreeSet::new(),
            github_poll_over_limit: 0,
            github_store: None,
            code_hosts: crate::code_host::CodeHosts::STANDARD,
            disk_generation: 0,
            disk_sweeps: Default::default(),
            cleanup: None,
            cleanup_published_node: None,
            next_cleanup_id: 0,
            cleanup_worker: None,
            review_merge_proofs: BTreeMap::new(),
            worktree_generation: 0,
            worktree_removals: 0,
            worktrees_answered: None,
            awaited_worktrees: Vec::new(),
            removed_worktrees: Vec::new(),
            next_worktree_removal_id: 0,
            unlisted_worktree_removal: None,
            workspace_removals_in_flight: HashSet::new(),
            gone_worktree_closes: BTreeSet::new(),
            next_task_operation_id: 0,
            next_repository_clone_id: 0,
            repository_clone_job: None,
            account_sign_in_job: None,
            account_added: None,
            next_ssh_hosts_id: 0,
            ssh_hosts_job: None,
            agent_definitions: None,
            own_devices: None,
            machine_profiles_job: None,
            ssh_host_endpoints: BTreeMap::new(),
            first_run_attempts: BTreeMap::new(),
            purpose_operation_target: None,
            created_purpose_writes_in_flight: HashMap::new(),
            unconfirmed_created_purposes: HashMap::new(),
            next_explorer_operation_id: 0,
            explorer_queue: VecDeque::new(),
            delta: snapshot_delta::DeltaState::default(),
            usage_edit: 1,
            agent_scope_cache: crate::agent_state::ScopeCache::default(),
            workspace_views,
            workspace_actions: VecDeque::new(),
            browser_pages: HashMap::new(),
            #[cfg(test)]
            test_dirs: Vec::new(),
        };
        runtime.sync_task_board();
        runtime.refresh_start_profiles();
        // A device that dials in and a paused paired machine are connected by
        // nothing at the start, so the first frame's rows are read here.
        runtime.refresh_device_snapshots();
        runtime.resync_navigator_focus();
        runtime.refresh_agent_scopes();
        // A sleep saved before this start is as closed as it was.
        runtime.sync_input_gate();
        runtime.take_up_owed_notices();
        if shortcuts_imported {
            runtime.persist_ui_state();
        }
        runtime
    }

    /// The gate the writers that bypass a node's terminal ask at the write.
    pub fn input_gate(&self) -> Arc<crate::input_gate::PaneInputGate> {
        Arc::clone(&self.input_gate)
    }

    /// Every node's terminals, reached once the shell has built them.
    pub(crate) fn set_terminals(
        &mut self,
        terminals: Arc<dyn hide_node_link::terminal::TerminalRoutes>,
    ) {
        self.terminals = terminals;
    }

    /// What the local cleanup leaves alone of the Herdr panes this machine's
    /// import record keeps, set once before the engine's first publish.
    pub(crate) fn hold_import_state(&mut self, held: crate::herdr_import::Held) {
        self.import_held = Arc::new(held);
    }

    /// Tells the shell that the start whose run holds the start line moved
    /// (`coordination::executor::StartLine`), so a mission's view, which
    /// counts that start under its cap, is made again on the next snapshot,
    /// and makes Desk's cards again, which read a start by its run.
    /// A run that let the line go answered for its start's wait until now:
    /// the machine that start waits on (`released`) reads its session again,
    /// so the wait is judged by lists read after the run whether or not
    /// anything there moved (`identity_wait::plan`).
    pub(crate) fn start_line_moved(&mut self, released: Option<&str>) {
        self.compose_desk_jobs();
        if let Some(context) = self.worker_context.as_ref() {
            context.notifier.notify();
        }
        if let Some(machine) = released {
            self.read_machine_again(machine);
        }
    }

    pub fn install_worker_context(
        &mut self,
        runtime: Weak<Mutex<Runtime>>,
        notifier: ChangeNotifier,
    ) {
        self.worker_context = Some(RuntimeWorkerContext { runtime, notifier });
        if self.snapshot.ui_state.right_panel_visible
            && self.snapshot.ui_state.right_panel_section == RightPanelSection::Sessions
        {
            self.request_sessions_refresh();
        }
    }

    pub(crate) fn take_state_save_worker(&mut self) -> Option<crate::recover::Resident> {
        self.state_save_worker.take()
    }

    /// The machine this core runs on.
    pub(crate) fn node(&self) -> &crate::node::NodeId {
        &self.node
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// The daemon installs only handles opened under its pinned registrations.
    /// An empty set still enforces the boundary; a client that pins nothing leaves this as `None`.
    /// Returns whether the front Workspace's View tabs, which waited for its
    /// root, began to restore, so the caller announces the change.
    pub fn set_file_roots(&mut self, roots: crate::files::FileRoots) -> bool {
        self.file_roots = Some(roots);
        self.restore_front_when_ready()
    }

    pub fn set_live(&mut self, context: LiveContext) {
        self.live_generation = self.live_generation.saturating_add(1);
        for request in &mut self.tab_focus_requests {
            request.pane_focus_confirmed = false;
        }
        if self.kit_states.contains_key(self.node.as_str()) {
            context
                .engine
                .set_codex_daemon(self.codex_daemon(self.node.as_str()));
        }
        self.live = Some(context);
        // A sleeping session can wake only over a connection.
        self.refresh_dormant_rows();
    }

    pub fn install_remote_control(&mut self, context: RemoteControlContext) {
        self.remote_controls
            .insert(context.target_id().to_owned(), context);
    }

    /// The installed connection owns coordinator writes even before its first
    /// successful read. Retired coordinators retain their distinct connector
    /// allocation until they stop, so removal or replacement revokes writes.
    pub(crate) fn remote_coordinator_is_current(
        &self,
        target_id: &str,
        engine: &crate::engine::SharedEngine,
    ) -> bool {
        self.remote_controls
            .get(target_id)
            .is_some_and(|context| crate::engine::same_engine(&context.engine(), engine))
    }

    /// The engine the core already holds for a connected device, for a
    /// daemon request that reads or writes one of its panes outside the
    /// attach set. A device that is not connected has none.
    pub(crate) fn device_engine(&self, target_id: &str) -> Option<crate::engine::SharedEngine> {
        let connected = self
            .snapshot
            .status
            .remote
            .iter()
            .any(|status| status.target_id == target_id && status.state == "connected");
        if !connected {
            return None;
        }
        self.remote_controls
            .get(target_id)
            .map(RemoteControlContext::engine)
    }

    pub(crate) fn install_remote_file_transport(
        &mut self,
        target_id: impl Into<String>,
        transport: devices::DeviceReach,
    ) {
        self.remote_file_transports
            .insert(target_id.into(), transport);
    }

    /// Reports the workspaces whose engine-named active tab the navigator
    /// could not place. Reconcile runs once a second, so only a change in the
    /// set is worth a diagnostic; repeating it every tick would grow the
    /// status section without saying anything new.
    fn report_unresolved_active_tabs(&mut self, current: BTreeSet<String>) {
        let added = current
            .difference(&self.unresolved_active_tabs)
            .cloned()
            .collect::<Vec<_>>();
        for entry in &added {
            let (workspace_id, tab_id) = entry
                .split_once('/')
                .expect("unresolved active tab entries carry both ids");
            self.push_diagnostic(
                "tab.active_unresolved",
                format!(
                    "Engine workspace {workspace_id} reports active tab {tab_id}, which is not in any checkout's tab list"
                ),
            );
        }
        self.unresolved_active_tabs = current;
    }

    fn push_diagnostic(&mut self, kind: impl Into<String>, message: impl Into<String>) {
        let diagnostic = DiagnosticSnapshot {
            kind: kind.into(),
            message: message.into(),
            occurred_at: unix_milliseconds(),
        };
        crate::diagnostic!(serde_json::json!({
            "kind": diagnostic.kind, "message": diagnostic.message, "occurred_at": diagnostic.occurred_at
        }));
        self.snapshot.status.diagnostics.push(diagnostic);
        // The list rides the revisioned rest section, so it is bounded: a
        // fault that repeats every few seconds otherwise grows what every
        // rest re-send carries for the life of the process.
        let excess = self
            .snapshot
            .status
            .diagnostics
            .len()
            .saturating_sub(DIAGNOSTIC_RETENTION);
        if excess > 0 {
            self.snapshot.status.diagnostics.drain(..excess);
        }
    }

    pub fn set_error(
        &mut self,
        kind: impl Into<String>,
        message: impl Into<String>,
        retryable: bool,
    ) {
        let kind = kind.into();
        let message = message.into();
        // `last_error` lives until the next event clears it, and no surface
        // reads it while a headless client or a fixture drives the core, so a
        // refusal that is not logged here leaves no trace at all.
        crate::diagnostic!(serde_json::json!({
            "component": "runtime",
            "kind": "error.reported",
            "error_kind": kind,
            "message": message,
            "retryable": retryable,
        }));
        self.snapshot.status.last_error = Some(LastErrorSnapshot {
            kind,
            message,
            retryable,
            occurred_at: unix_milliseconds(),
            request_id: None,
            confirm: None,
            home: false,
            pane_id: None,
        });
    }

    /// A refusal that answers one request, named so the surface that sent it
    /// reads it as its own (`LastErrorSnapshot::request_id`).
    pub(crate) fn set_request_error(
        &mut self,
        kind: impl Into<String>,
        message: impl Into<String>,
        retryable: bool,
        request_id: Option<&str>,
    ) {
        self.set_error(kind, message, retryable);
        if let Some(error) = self.snapshot.status.last_error.as_mut() {
            error.request_id = request_id.map(str::to_owned);
        }
    }

    pub fn dispatch_json(&mut self, bytes: &[u8]) -> bool {
        let event = match events::decode(bytes) {
            Ok(event) => event,
            Err(error) => {
                self.set_error(error.kind, error.message, false);
                return true;
            }
        };

        // A stale sidebar row has no action left to offer. Reject the whole
        // open/disclosure intent before focus, persistence or visit effects.
        if let Event::FocusCheckout(payload) = &event
            && !self.snapshot.navigator.workspaces.iter().any(|workspace| {
                workspace.id == payload.workspace_id
                    && workspace
                        .checkouts
                        .iter()
                        .any(|checkout| checkout.id == payload.checkout_id)
            })
        {
            self.push_diagnostic(
                "checkout.row_stale",
                format!(
                    "Checkout {} is not available in {}",
                    payload.checkout_id, payload.workspace_id
                ),
            );
            return true;
        }

        // A keystroke in a document is as frequent as terminal input and
        // moves no area either: its first edit keeps its own displays open,
        // and the next snapshot read's sync publishes that. Neither moves the
        // operator's look, so neither is a selection to read.
        let high_frequency = event.is_terminal_io() || matches!(event, Event::FileDraft(_));
        if high_frequency {
            return self.dispatch_event(event, true);
        }
        // Everything one event changes is one selection: the look it leaves
        // is read once, in the event's own frame (`look.rs`).
        let (changed, read) = self.change_look(|runtime| runtime.dispatch_event(event, false));
        changed || read
    }

    /// Applies one decoded event and everything that follows from it in the
    /// same frame.
    fn dispatch_event(&mut self, event: Event, high_frequency: bool) -> bool {
        let cleared_error = self.snapshot.status.last_error.take().is_some();
        let intent = self
            .separate_view_areas()
            .then(|| AreaIntent::of(&event))
            .flatten();
        let chooses_workspace = matches!(
            event,
            Event::FocusCheckout(_) | Event::FocusPane(_) | Event::FocusTab(_)
        );
        let supersedes_memory = matches!(event, Event::FocusDevice(_) | Event::FileFocus(_));
        let visible_tab_before = chooses_workspace
            .then(|| self.focused_visible_tab_id())
            .flatten();
        let mut changed = self.apply(event) || cleared_error;
        if supersedes_memory && self.snapshot.status.last_error.is_none() {
            self.supersede_memory_navigation();
        }
        if (chooses_workspace || supersedes_memory) && self.snapshot.status.last_error.is_none() {
            self.supersede_start_navigation();
        }
        // A committed visit to another tab wakes what sleeps there (PRD
        // agent-sleep B12); a refused one moved nothing.
        if chooses_workspace && self.snapshot.status.last_error.is_none() {
            changed |= self.agent_sleep_visit(visible_tab_before.as_deref());
        }
        // The areas follow the event that moved the screen, in the same
        // frame (D-08); terminal input and output and a document's
        // keystrokes never move them, so they skip the pass.
        if self.separate_view_areas() && !high_frequency {
            if let Some(intent) = intent
                && self.snapshot.status.last_error.is_none()
            {
                self.apply_area_intent(intent);
                // The call is numbered even when nothing else moved (an
                // open of the view already shown), and the shell must hear it.
                changed = true;
            }
            if chooses_workspace && self.snapshot.status.last_error.is_none() {
                self.mark_front_chosen();
            }
            changed |= self.sync_workspace_view();
        }
        // Every event that can move the visible tab funnels through here, so
        // the attach window is maintained once rather than at each of the four
        // places a tab becomes visible.
        let released = self.track_visible_tab_attachments();
        changed || released
    }
}

/// One tab's panes, as the navigator draws them.
///
/// Lifted out of the placement loop so every section projects a pane row
/// through the same code: a row that differed between sections would be a
/// second definition of what a pane is.
fn project_layout_panes(
    layout: &crate::sidebar::SessionLayoutPayload,
    payload: &SessionSnapshotPayload,
    projected_agents: &[SidebarAgentSnapshot],
    listening_ports: &[crate::model::ListeningPortSnapshot],
    fallback_cwd: &str,
) -> Vec<PaneSnapshot> {
    layout
        .panes
        .iter()
        .map(|pane| {
            let agent = projected_agents
                .iter()
                .find(|agent| agent.pane_id == pane.pane_id);
            let source = payload
                .panes
                .iter()
                .find(|source| source.pane_id == pane.pane_id);
            let cwd = source
                .and_then(|source| source.cwd.clone())
                .or_else(|| {
                    payload
                        .agents
                        .iter()
                        .find(|source| {
                            source.pane_id.as_deref().or(source.id.as_deref())
                                == Some(pane.pane_id.as_str())
                        })
                        .and_then(|source| source.cwd.clone())
                })
                .unwrap_or_else(|| fallback_cwd.to_owned());
            let ports = crate::ports::attributed_ports(&cwd, listening_ports);
            PaneSnapshot {
                device_id: Default::default(),
                device_pane_id: Default::default(),
                start_claim: source.and_then(|source| {
                    source
                        .start_claim
                        .as_deref()
                        .filter(|label| crate::start_claim::is_reserved(label))
                        .or_else(|| {
                            source
                                .label
                                .as_deref()
                                .filter(|label| crate::start_claim::is_reserved(label))
                        })
                        .map(str::to_owned)
                }),
                terminal_id: source.and_then(|source| source.terminal_id.clone()),
                failed_terminal_id: source.and_then(|source| source.failed_terminal_id.clone()),
                conversation_kept: source.is_some_and(|source| source.conversation_kept),
                id: pane.pane_id.clone(),
                engine_label: source
                    .and_then(|source| crate::start_claim::public_label(source.label.as_deref())),
                terminal_title: source.and_then(|source| {
                    crate::start_claim::public_label(source.terminal_title.as_deref())
                }),
                cwd: cwd.clone(),
                // This projection cannot see the read record ledger, so both
                // read-dependent values are refilled from the navigator's
                // agent rows once those are final; see
                // `sync_pane_status_from_agents`.
                status_code: agent
                    .map(|agent| agent.status_code)
                    .unwrap_or(AgentStatusCode::Unknown),
                requires_close_confirmation: agent
                    .is_some_and(|agent| agent.requires_close_confirmation),
                requires_close_status_check: agent
                    .is_some_and(|agent| agent.requires_close_status_check),
                identity_label: agent.map(|agent| agent.identity_label.clone()),
                activity_at_unix_ms: agent.and_then(|agent| agent.changed_at_unix_ms),
                fork: pane_fork_snapshot(agent),
                ports,
                servers: crate::ports::attributed_servers(&cwd, listening_ports),
                // Both are refilled from the final agent list once the read
                // axis and the lineage are applied; see `sync_pane_lineage`.
                children: None,
                lineage_path: Vec::new(),
                sleep: None,
                sleep_action: None,
            }
        })
        .collect()
}

fn find_workspace_for_context<'a>(
    node: &crate::node::NodeId,
    workspaces: &'a mut Vec<crate::model::WorkspaceSnapshot>,
    context_path: Option<&str>,
    session_workspace_id: &str,
    paths: &workspace::PathIndex,
    unresolved_roots: &mut Vec<String>,
) -> Option<&'a mut crate::model::WorkspaceSnapshot> {
    let Some(raw_path) = context_path else {
        return workspaces
            .iter()
            .position(|workspace| workspace.id == session_workspace_id)
            .and_then(|index| workspaces.get_mut(index));
    };
    // The root was read by the node outside the runtime lock; a directory
    // the index does not carry is placed by its own path and reported,
    // never by reading the folder from here.
    if !paths.knows(raw_path) {
        unresolved_roots.push(raw_path.to_owned());
    }
    let root = paths.root(raw_path);
    let normalized = root.clone();
    // A navigator project records the engine workspaces occupying it. One
    // engine workspace can span two repositories and so two projects, so the
    // pane's directory picks between them. The path comparisons below are the
    // fallback for a registration the engine has no workspace for, and for a
    // catalog precomputed from a slightly older session.
    let carrying = workspaces
        .iter()
        .enumerate()
        .filter(|(_, workspace)| {
            workspace
                .session_workspace_ids
                .iter()
                .any(|id| id == session_workspace_id)
        })
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    // When several registered folders hold the path (a project under a
    // project, such as one inside the home folder), the deepest one places
    // it, and the one the engine workspace belongs to wins between equals
    // (PRD home-folder-project D-07).
    if let Some(index) = deepest_holder(workspaces, paths, raw_path, &normalized, &carrying)
        .or_else(|| carrying.first().copied())
    {
        return workspaces.get_mut(index);
    }
    let mut temporary = workspace::inspect_temporary(&root, node.as_str(), paths);
    temporary.session_workspace_ids = vec![session_workspace_id.to_owned()];
    workspaces.push(temporary);
    workspaces.last_mut()
}

/// The workspace whose checkout or project folder is the deepest one holding
/// the pane's folder (`raw_path`, `normalized` once the index placed it); of
/// equals, one in `carrying` (the workspaces the pane's engine workspace
/// belongs to), then the first.
fn deepest_holder(
    workspaces: &[crate::model::WorkspaceSnapshot],
    paths: &workspace::PathIndex,
    raw_path: &str,
    normalized: &str,
    carrying: &[usize],
) -> Option<usize> {
    let project_holds = |root: &str| {
        let root = workspace::comparison_by_names(Path::new(root));
        (normalized == root || normalized.starts_with(&format!("{}/", root.trim_end_matches('/'))))
            .then_some(root.len())
    };
    let checkout_holds = |root: &str| {
        path_is_within_checkout(paths, raw_path, root)
            .then(|| workspace::comparison_by_names(Path::new(root)).len())
    };
    workspaces
        .iter()
        .enumerate()
        .filter_map(|(index, workspace)| {
            let depth = workspace
                .checkouts
                .iter()
                .filter_map(|checkout| {
                    checkout_holds(&checkout.path).or_else(|| project_holds(&checkout.path))
                })
                .chain(project_holds(&workspace.path))
                .max()?;
            Some((index, depth))
        })
        .max_by_key(|&(index, depth)| (depth, carrying.contains(&index), std::cmp::Reverse(index)))
        .map(|(index, _)| index)
}

fn path_is_within_checkout(paths: &workspace::PathIndex, path: &str, checkout_path: &str) -> bool {
    let path = PathBuf::from(paths.comparison(path));
    let checkout_path = PathBuf::from(workspace::comparison_by_names(Path::new(checkout_path)));
    // `Path::starts_with` compares path components, so `barista` cannot
    // match the checkout component `bar`.
    path.starts_with(checkout_path.as_path())
}

/// Projects the two fork facts the pane header renders from.
///
/// A pane with no agent is neither forkable nor a fork, which is why the
/// default carries both answers rather than the snapshot holding an optional.
pub fn pane_fork_snapshot(agent: Option<&SidebarAgentSnapshot>) -> PaneForkSnapshot {
    let Some(agent) = agent else {
        return PaneForkSnapshot::default();
    };
    let available = is_forkable(Some(agent.agent_kind.as_str()), agent.session_id.as_deref());
    PaneForkSnapshot {
        available,
        reason: (!available && forkable(&agent.agent_kind).is_some())
            .then_some(crate::model::AgentActionRefusal::NoConversation),
        forked_from: agent.forked_from.clone(),
    }
}

pub fn validate_options(options: &CoreOptions) -> Result<(), &'static str> {
    if options.schema_version != SCHEMA_VERSION {
        return Err("options schema version does not match");
    }
    if options.app_state_path.trim().is_empty() {
        return Err("app_state_path must not be empty");
    }
    if options
        .home
        .as_ref()
        .is_some_and(|home| !std::path::Path::new(home).is_absolute())
    {
        return Err("home must be null or an absolute path");
    }
    Ok(())
}

/// What a waiting child is waiting for, in the words the tooltip uses.
///
/// It names the demand when there is one, because "waiting for an approval"
/// and "running with nothing to show for it" ask different things of the
/// operator.
/// The agent line for one worktree row.
///
/// Empty with no reason is nobody working here; empty with a reason is a
/// worktree Hide cannot see into. Keeping those two apart is the whole point
/// of the third uninstrumented position (PRD B35, D-60).
fn worktree_agent_line(
    panes: Option<&HashSet<String>>,
    chips: &HashMap<String, crate::model::AgentChipSnapshot>,
    instrumentation: &HashMap<String, crate::model::PaneChildrenSnapshot>,
    order: &[SidebarAgentSnapshot],
) -> crate::model::WorktreeAgentLineSnapshot {
    let Some(panes) = panes else {
        return crate::model::WorktreeAgentLineSnapshot::default();
    };
    // The sidebar's order, so the two screens read the same way.
    let agents = order
        .iter()
        .filter(|agent| panes.contains(&agent.pane_id))
        .filter_map(|agent| chips.get(&agent.pane_id).cloned())
        .collect::<Vec<_>>();
    // The first reason in the resolution order the crate declares, rather
    // than the first one the pane iteration happened to reach.
    let worst = order
        .iter()
        .filter(|agent| panes.contains(&agent.pane_id))
        .filter_map(|agent| instrumentation.get(&agent.pane_id))
        .filter_map(|children| children.uninstrumented_code.as_deref())
        .filter_map(hide_agent_hooks::diagnosis::UninstrumentedReason::from_code)
        .min();
    crate::model::WorktreeAgentLineSnapshot {
        agents,
        uninstrumented_reason: worst.map(|reason| reason.message().to_owned()),
        uninstrumented_label: worst.map(|reason| reason.accessibility_label().to_owned()),
        uninstrumented_code: worst.map(|reason| reason.code().to_owned()),
    }
}

/// Brings the removed native app's pane chords across once: only while the core's own
/// set is empty and no import ran before, so a set the operator edited here,
/// or reset to defaults after the import, is never overwritten. Returns
/// whether the UI state changed and needs saving. A file that is there but
/// cannot be used is recorded and left for the next launch to try again.
fn import_native_app_shortcuts(snapshot: &mut Snapshot, source: &Path) -> bool {
    let ui_state = &mut snapshot.ui_state;
    if ui_state.shortcut_bindings_imported || !ui_state.shortcut_bindings.is_empty() {
        return false;
    }
    let refused = match persistence::read_native_app_shortcuts(source) {
        persistence::NativeAppShortcuts::Missing => return false,
        persistence::NativeAppShortcuts::Found(bindings) if events::bindings_fit(&bindings) => {
            crate::diagnostic!(serde_json::json!({
                "component": "ui_state",
                "kind": "ui_state.shortcuts_imported",
                "message": "Pane shortcuts were brought across from the macOS app",
                "count": bindings.len(),
            }));
            ui_state.shortcut_bindings = bindings;
            ui_state.shortcut_bindings_imported = true;
            return true;
        }
        persistence::NativeAppShortcuts::Found(_) => "too many or too long",
        persistence::NativeAppShortcuts::Unreadable => "unreadable",
    };
    let message = format!("The macOS app's pane shortcuts were not brought across: {refused}");
    crate::diagnostic!(serde_json::json!({
        "component": "ui_state",
        "kind": "ui_state.shortcut_import_failed",
        "message": message,
        "fallback": "defaults"
    }));
    snapshot.status.diagnostics.push(DiagnosticSnapshot {
        kind: "ui_state.shortcut_import_failed".to_owned(),
        message,
        occurred_at: unix_milliseconds(),
    });
    false
}

/// A mark no other connection has written: this process's start, its id and
/// how many marks it has made. Two hided processes never share a pid at the
/// same millisecond, and one never makes the same count twice.
fn read_mark(made: u64) -> String {
    format!(
        "{:x}-{:x}-{made:x}",
        unix_milliseconds(),
        std::process::id()
    )
}

pub(crate) fn unix_milliseconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.cancel_memory_pass();
        self.input_requests.close();
        for control in self.input_requests.take_controls() {
            self.terminals.control(control);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;

/// PRD home-folder-project D-07: a path held by a project and by a project
/// under it is placed by the deeper one.
#[cfg(test)]
mod deepest_holder_tests {
    use super::*;

    fn space(path: &str) -> crate::model::WorkspaceSnapshot {
        workspace::inspect_temporary(path, "node", &workspace::PathIndex::NONE)
    }

    #[test]
    fn a_folder_inside_a_nested_project_is_placed_by_the_nested_project() {
        let none = &workspace::PathIndex::NONE;
        let spaces = [
            space("/home/me"),
            space("/home/me/work/app"),
            space("/home/me/other"),
        ];
        let at = |path: &str, carrying: &[usize]| {
            deepest_holder(&spaces, none, path, none.root(path).as_str(), carrying)
        };
        // Whichever is listed first, the deepest holder wins.
        assert_eq!(at("/home/me/work/app/src", &[]), Some(1));
        assert_eq!(at("/home/me/work/app", &[]), Some(1));
        assert_eq!(at("/home/me/work/notes", &[]), Some(0));
        assert_eq!(at("/home/me", &[]), Some(0));
        assert_eq!(at("/elsewhere", &[]), None);
        // Of equal holders the one the engine workspace belongs to wins; a
        // deeper holder wins over a carrying one that holds less.
        let twins = [space("/home/me/work"), space("/home/me/work")];
        let twin = |carrying: &[usize]| {
            deepest_holder(&twins, none, "/home/me/work/x", "/home/me/work/x", carrying)
        };
        assert_eq!((twin(&[]), twin(&[1])), (Some(0), Some(1)));
        assert_eq!(at("/home/me/work/app/src", &[0]), Some(1));
    }
}

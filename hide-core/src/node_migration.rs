//! The one-time conversion of a state folder written before node ids existed
//! (PRD core-host-node D-23, B2).
//!
//! Every store used to name the machine the core ran on `"local"`. A key
//! holding that word names whichever machine reads it, so a folder copied to
//! another machine would point at the wrong one without an error. Each key
//! that names this machine is rewritten once to its node id; the keys that
//! name it only by being unqualified (a raw engine pane or tab id, a path) are
//! covered instead by `node.json`, the folder's statement of which node owns
//! every unqualified key in it. `KEYS` lists both kinds for every store.
//!
//! The conversion runs in the daemon before the core is created, under the
//! daemon lock. It is safe to run on every start: a store with nothing left
//! to convert is not written. Each file is replaced in one step (an atomic
//! rename, or one SQLite transaction), the files it changes are copied to
//! `node-migration-backup/` first, and `node.json` is written last. A failure
//! stops the start and names the file; the files not yet converted are
//! untouched, and a retry converges.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::node::{LEGACY_LOCAL_DEVICE_ID as LEGACY, NodeId};

mod devices;
mod id_map;
#[cfg(test)]
pub(crate) mod upgrade_tests;
pub use devices::{DeviceNames, name_devices};

/// The first place in `value`, a core state as it is saved or sent, that
/// still names the device `device` after it took another id.
pub(crate) fn still_naming_device(value: &Value, device: &str) -> Option<String> {
    id_map::still_naming_id(value, device, true, "")
}

pub const MARKER_FILE: &str = "node.json";
/// The Hide AI settings' name in a move's copy. They move with the core
/// (PRD core-host-node-move Q7) but live outside the state folder
/// (`hide_ai::settings::settings_path`), so the copy's functions are told
/// where each machine keeps them.
pub const AI_SETTINGS: &str = "ai.json";
pub const BACKUP_DIR: &str = "node-migration-backup";
pub(crate) const MARKER_VERSION: u32 = 1;

pub const CORE_STATE: &str = "core-state.json";
pub(crate) const WORKSPACE_VIEWS: &str = "workspace-views.json";
const LABELS: &str = "labels.json";
/// The delivery ledger's name in `KEYS` and its rewrites, which address it in
/// the shape of the JSON file builds before the store kept it in; the store
/// itself is [`DELIVERY_STORE`], read and written through [`read_store`] and
/// [`write_store`].
const DELIVERY_LEDGER: &str = "delivery-ledger.json";
/// The delivery ledger's file (`delivery::store`).
const DELIVERY_STORE: &str = hide_kit::layout::DELIVERY_STORE;
const PROJECT_MEMORY: &str = hide_memory::DATABASE_FILE;
pub(crate) const SESSION_SEARCH: &str = "session-search.sqlite3";
const LINKS: &str = "links.sqlite3";
const LOCAL_ISSUES: &str = "local-issues.json";
/// The panes the doorbell holds as a draft (`composer_store`) and what each
/// pane's hooks last reported (`agent_hooks::facts`). Written only by builds
/// that have node ids; a device's pane is named by its device id.
const COMPOSER_MARKS: &str = "composer-marks.json";
const HOOK_FACTS: &str = "hook-facts.json";
/// The operator's words waiting for each pane's agent (`input_queue`), by
/// the pane's id as the core names it.
const INPUT_QUEUE: &str = hide_kit::layout::INPUT_QUEUE;
/// The Conductors' missions (`hide_kit::layout::missions`). Written only by
/// builds that have node ids, so the layer-1 conversion has nothing in it to
/// rewrite; a change of a machine's id maps its machines, panes and projects.
pub(crate) const MISSIONS: &str = "missions.json";
/// The mission folder (`hide_kit::layout::missions_dir`): each mission's
/// file in it is a book of that one mission, so the `MISSIONS` rows place
/// its keys, and every pass that rewrites `MISSIONS` rewrites each of them
/// the same way (`mission_files`), including the index metadata identities.
pub(crate) const MISSIONS_DIR: &str = hide_kit::layout::MISSIONS_DIR;
const FACTORY: &str = "factory.sqlite3";
/// How one machine-bound key is kept pointing at the right machine.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mechanism {
    /// The value or key `"local"` is rewritten to the node id.
    Rewritten,
    /// The key names this machine by being unqualified; `node.json` says
    /// which node that is.
    Owned,
}

/// How a machine-bound key changes when a machine it names is given
/// another id, as the naming of devices by their machines' ids does
/// (`devices`). A change never guesses: a key the table leaves naming a
/// machine by its old id stops it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Moves {
    /// A machine id: the new owner's old id becomes its node id, the old
    /// owner's node id becomes the id the result gives it.
    Device,
    /// An engine pane id: unqualified for the owner, `remote:<id>:pane:` for
    /// any other machine.
    Pane,
    /// An engine tab id, the same way.
    Tab,
    /// A registered project's id (`workspace:` for the owner,
    /// `remote:<id>:project:` otherwise), through the source's id table.
    Registration,
    /// A checkout's id, through the same table.
    Checkout,
    /// A session fold: a registration id or `cleanup/<machine>`.
    Fold,
    /// The owner's own setting, which stays, beside the `device_*` map that
    /// keeps the same setting for every other machine (`id_map::OWN_PATHS`).
    OwnPath(&'static str),
    /// The label records, which name the owner alone on disk.
    Labels,
    /// Moved by code that reads the whole file, not by the pattern: the
    /// ledger's host scopes and spawn machines, the View layouts' tabs.
    Whole,
    /// Names its machine through a sibling machine id or a node id no owner
    /// change touches (a path beside its `device_id`, a native machine id),
    /// or by a project path every core reads the same
    /// whichever machine holds the project (an issue source, a base branch,
    /// an opened Inactive group, the Explorer's selection): it stays as it
    /// is.
    Stays,
}

/// Every key in the state folder that names a machine, by file and JSON
/// pointer pattern (`*` is every array element or object key, a number the
/// array's element at that place), how the
/// layer-1 conversion keeps it, and how a change of a machine's id changes
/// it. The contract
/// tests hold a fully populated folder to this list in every shape (the
/// owner's, a linked node's, a dialed device's), so a store that gains a
/// machine-bound key must be added here.
pub const KEYS: &[(&str, &str, Mechanism, Moves)] = &[
    (
        hide_kit::layout::USAGE_STORE,
        "native node ids in devices, events, daily, cursors and backfills; qualified paths",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        hide_kit::layout::SUGGESTIONS_STORE,
        "every project column: a Project identity, the native node id and its root",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        CORE_STATE,
        "/workspace_registrations/*/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/workspace_registrations/*/id",
        Mechanism::Owned,
        Moves::Registration,
    ),
    (
        CORE_STATE,
        "/workspace_registrations/*/primary_checkout_id",
        Mechanism::Owned,
        Moves::Checkout,
    ),
    (
        CORE_STATE,
        "/workspace_registrations/*/path",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        CORE_STATE,
        "/device_registrations/*/id",
        Mechanism::Rewritten,
        Moves::Whole,
    ),
    (
        CORE_STATE,
        "/focused_device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/expanded_inactive_project_device_ids/*",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/home_retire/*/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/home_retire/*/registration_id",
        Mechanism::Owned,
        Moves::Registration,
    ),
    (
        CORE_STATE,
        "/recent_checkouts/*/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/recent_checkouts/*/checkout_id",
        Mechanism::Owned,
        Moves::Checkout,
    ),
    (
        CORE_STATE,
        "/device_expanded_paths/{key}",
        Mechanism::Rewritten,
        Moves::OwnPath("expanded_paths"),
    ),
    // Add a project's last folder by machine, beside this machine's own.
    (
        CORE_STATE,
        "/device_add_project_folders/{key}",
        Mechanism::Owned,
        Moves::OwnPath("add_project_folder"),
    ),
    (
        CORE_STATE,
        "/add_project_folder",
        Mechanism::Owned,
        Moves::OwnPath("device_add_project_folders"),
    ),
    // Each agent's 권한 by machine, beside this machine's own.
    (
        CORE_STATE,
        "/device_agent_permissions/{key}",
        Mechanism::Owned,
        Moves::OwnPath("agent_permissions"),
    ),
    (
        CORE_STATE,
        "/agent_permissions/{key}",
        Mechanism::Owned,
        Moves::OwnPath("device_agent_permissions"),
    ),
    (
        CORE_STATE,
        "/selected_pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/expanded_agent_pane_ids/*",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/sessions_expanded_agent_pane_ids/*",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/detail/items/*/workspace_id",
        Mechanism::Owned,
        Moves::Registration,
    ),
    (
        CORE_STATE,
        "/detail/items/*/checkout_id",
        Mechanism::Owned,
        Moves::Checkout,
    ),
    (
        CORE_STATE,
        "/detail/items/*/session/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    // The pane the front 보기 slot belongs to, and the slots of the panes
    // not in front.
    (CORE_STATE, "/detail_pane", Mechanism::Owned, Moves::Pane),
    (
        CORE_STATE,
        "/detail_panes/*/pane",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/detail_panes/*/slot/items/*/workspace_id",
        Mechanism::Owned,
        Moves::Registration,
    ),
    (
        CORE_STATE,
        "/detail_panes/*/slot/items/*/checkout_id",
        Mechanism::Owned,
        Moves::Checkout,
    ),
    (
        CORE_STATE,
        "/detail_panes/*/slot/items/*/session/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    // Slot cards moving to their pane's desk, waiting for its tab.
    (
        CORE_STATE,
        "/moving_cards/*/pane",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/moving_cards/*/cards/*/workspace_id",
        Mechanism::Owned,
        Moves::Registration,
    ),
    (
        CORE_STATE,
        "/moving_cards/*/cards/*/checkout_id",
        Mechanism::Owned,
        Moves::Checkout,
    ),
    (
        CORE_STATE,
        "/moving_cards/*/cards/*/session/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    // The sidebar's project, written only by builds that have node ids.
    (
        CORE_STATE,
        "/sidebar_project/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/sidebar_project/workspace_id",
        Mechanism::Owned,
        Moves::Registration,
    ),
    // The Overview map's choices name each project and session by its
    // machine, project and pane; a session's digest names no machine.
    // Written only by builds that have node ids.
    (
        CORE_STATE,
        "/overview_graph/hidden_projects/*/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/overview_graph/hidden_projects/*/workspace_id",
        Mechanism::Owned,
        Moves::Registration,
    ),
    (
        CORE_STATE,
        "/overview_graph/folded_projects/*/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/overview_graph/folded_projects/*/workspace_id",
        Mechanism::Owned,
        Moves::Registration,
    ),
    (
        CORE_STATE,
        "/overview_graph/team_folds/*/session/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/overview_graph/team_folds/*/session/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/overview_graph/project_places/*/scope/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/overview_graph/project_places/*/scope/workspace_id",
        Mechanism::Owned,
        Moves::Registration,
    ),
    (
        CORE_STATE,
        "/overview_graph/project_places/*/key/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/overview_graph/project_places/*/key/workspace_id",
        Mechanism::Owned,
        Moves::Registration,
    ),
    (
        CORE_STATE,
        "/overview_graph/session_places/*/scope/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/overview_graph/session_places/*/scope/workspace_id",
        Mechanism::Owned,
        Moves::Registration,
    ),
    (
        CORE_STATE,
        "/overview_graph/session_places/*/key/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/overview_graph/session_places/*/key/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    // Written by builds before the recent place order; read once into
    // `recent_places`, and listed while a folder may still hold it.
    (
        CORE_STATE,
        "/recent_pane_ids/*",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/recent_places/*/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/pane_text_scales/{key}",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/pane_read_records/{key}",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/pane_read_records/*/descendant_signals/*/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/pane_completions/{key}",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/pane_launches/{key}",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/request_verbs/{key}",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/pane_terminal_sizes/{key}",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/resolved_sessions/{key}",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/revisit_sessions/{key}",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/pinned_sessions/{key}",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/session_resolution_inputs/{key}",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/agent_sleep/stamps/{key}",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/agent_sleep/records/{key}",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/agent_sleep/records/*/parent_pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/agent_sleep/records/*/cwd",
        Mechanism::Owned,
        Moves::Stays,
    ),
    // A fork's source pane is the engine's own token, which a device's agent
    // keeps as that device's raw pane id (the projection scopes only the
    // parent), so it names no machine and `SleepScope` reads it either way.
    (
        CORE_STATE,
        "/agent_sleep/records/*/fork_source",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        CORE_STATE,
        "/agent_sleep/dormant/*/node_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/agent_sleep/dormant/*/old_pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/agent_sleep/dormant/*/cwd",
        Mechanism::Owned,
        Moves::Stays,
    ),
    // An archived session names each member's machine, its pane, the pane
    // a resume made and the registration it holds; its folders stay beside
    // that machine id.
    (
        CORE_STATE,
        "/session_archive/*/members/*/machine",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/session_archive/*/members/*/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/session_archive/*/members/*/resume/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/session_archive/*/members/*/registration/actor/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        CORE_STATE,
        "/session_archive/*/members/*/registration/actor/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/session_archive/*/project_root",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        CORE_STATE,
        "/session_archive/*/members/*/checkout_path",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        CORE_STATE,
        "/session_archive/*/members/*/cwd",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        CORE_STATE,
        "/factory_secretary_pane",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        CORE_STATE,
        "/expanded_paths/*",
        Mechanism::Owned,
        Moves::OwnPath("device_expanded_paths"),
    ),
    (CORE_STATE, "/selected_path", Mechanism::Owned, Moves::Stays),
    (
        CORE_STATE,
        "/focused_checkout_id",
        Mechanism::Owned,
        Moves::Checkout,
    ),
    (
        CORE_STATE,
        "/collapsed_workspace_ids/*",
        Mechanism::Owned,
        Moves::Registration,
    ),
    (
        CORE_STATE,
        "/collapsed_checkout_ids/*",
        Mechanism::Owned,
        Moves::Checkout,
    ),
    (
        CORE_STATE,
        "/expanded_checkout_ids/*",
        Mechanism::Owned,
        Moves::Checkout,
    ),
    (
        CORE_STATE,
        "/session_collapsed_checkout_ids/*",
        Mechanism::Owned,
        Moves::Checkout,
    ),
    // 놔두기 on a 흘린 것 row, by the worktree's checkout (PRD
    // project-panel-results D-08).
    (
        CORE_STATE,
        "/stray_dismissals/{key}",
        Mechanism::Owned,
        Moves::Checkout,
    ),
    (
        CORE_STATE,
        "/session_open_folds/*",
        Mechanism::Rewritten,
        Moves::Fold,
    ),
    (
        CORE_STATE,
        "/project_base_branches/{key}",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        CORE_STATE,
        "/project_issue_sources/{key}",
        Mechanism::Owned,
        Moves::Stays,
    ),
    // A Project choice is keyed by the digest of its machine's id and root
    // and carries that id, so a machine's new id re-keys its records
    // (`id_map`, the Projects' choices).
    (
        CORE_STATE,
        "/project_settings/{key}",
        Mechanism::Owned,
        Moves::Whole,
    ),
    (
        CORE_STATE,
        "/project_settings/*/device_id",
        Mechanism::Owned,
        Moves::Whole,
    ),
    // The names the operator gave tabs of the owner's own engine, by tab id.
    (
        CORE_STATE,
        "/operator_tab_names/{key}",
        Mechanism::Owned,
        Moves::Tab,
    ),
    (
        CORE_STATE,
        "/expanded_inactive_checkout_project_paths/*",
        Mechanism::Owned,
        Moves::Stays,
    ),
    // A folded head of another machine's work: that machine's own device id
    // and a folder, as the 다른 체크아웃 fold keys by folder.
    (
        CORE_STATE,
        "/folded_guest_work/*",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/path",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/agent_layout",
        Mechanism::Owned,
        Moves::Whole,
    ),
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/agent_groups",
        Mechanism::Owned,
        Moves::Whole,
    ),
    // A start's effect keeps the engine's own ids (the raw workspace, seed
    // tab and bound panes), which name no machine.
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/agent_starts",
        Mechanism::Owned,
        Moves::Whole,
    ),
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/tab_views/{key}",
        Mechanism::Owned,
        Moves::Tab,
    ),
    // An older file's one View list, read once into the desks
    // (`workspace_views`, schema 6); a move before that first read still
    // finds it.
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/view_layout",
        Mechanism::Rewritten,
        Moves::Whole,
    ),
    // Each Agent tab's desk: its tab and its Views, whose openers and cards
    // name machines at any depth; and the Views on no desk (PRD
    // lane-desk-pair-view D-06, D-19).
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/trays/*/tab",
        Mechanism::Owned,
        Moves::Tab,
    ),
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/trays/*/layout",
        Mechanism::Rewritten,
        Moves::Whole,
    ),
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/shelf",
        Mechanism::Rewritten,
        Moves::Whole,
    ),
    // A pane move's receipt, kept without expiry, names its Workspace's
    // machine and the public ids of the panes and tabs it was asked to move;
    // its terminal, native workspace and result are the machine's own engine
    // ids, which name no machine. Written only by builds that have node ids.
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/pane_moves/*/request/workspace/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/pane_moves/*/request/source/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/pane_moves/*/request/source/tab_id",
        Mechanism::Owned,
        Moves::Tab,
    ),
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/pane_moves/*/request/destination/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/pane_moves/*/request/destination/tab_id",
        Mechanism::Owned,
        Moves::Tab,
    ),
    // A View's opener names its agent's machine at any depth of the layout
    // tree (`each_opener`);
    // the comments name their recipient's and their screenshot's machine
    // (PRD view-opener-feedback D-23).
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/feedback/comments/*/recipient/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/feedback/comments/*/shot/node",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        WORKSPACE_VIEWS,
        "/workspaces/*/feedback/waiting/*/to/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        LABELS,
        "/targets/{key}",
        Mechanism::Rewritten,
        Moves::Labels,
    ),
    (LABELS, "/targets/*/{key}", Mechanism::Owned, Moves::Labels),
    // A device's marks, kept under `device:<id>` with its own pane ids.
    (
        LABELS,
        "/devices/{key}",
        Mechanism::Rewritten,
        Moves::Labels,
    ),
    (
        DELIVERY_LEDGER,
        "/letters/*/sender/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        DELIVERY_LEDGER,
        "/letters/*/recipient/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        DELIVERY_LEDGER,
        "/letters/*/watch_warning/target/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        DELIVERY_LEDGER,
        "/watches/*/parent/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        DELIVERY_LEDGER,
        "/watches/*/target/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        DELIVERY_LEDGER,
        "/agents/*/machine",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        DELIVERY_LEDGER,
        "/agents/*/actor/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        DELIVERY_LEDGER,
        "/agents/*/native_machine",
        Mechanism::Rewritten,
        Moves::Stays,
    ),
    (
        DELIVERY_LEDGER,
        "/letters/*/sender/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        DELIVERY_LEDGER,
        "/letters/*/recipient/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        DELIVERY_LEDGER,
        "/letters/*/watch_warning/target/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        DELIVERY_LEDGER,
        "/watches/*/parent/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        DELIVERY_LEDGER,
        "/watches/*/target/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        DELIVERY_LEDGER,
        "/agents/*/actor/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        DELIVERY_LEDGER,
        "/agents/*/pane",
        Mechanism::Owned,
        Moves::Stays,
    ),
    // A registration waiting for its agent's session is judged by the writer
    // of the machine it names, so that machine follows its id; its pane is
    // that machine's own (`coordination::identity_wait`).
    (
        DELIVERY_LEDGER,
        "/identity_waits/*/machine",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        DELIVERY_LEDGER,
        "/identity_waits/*/pane",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        DELIVERY_LEDGER,
        "/agents/*/host_scope",
        Mechanism::Owned,
        Moves::Whole,
    ),
    (
        DELIVERY_LEDGER,
        "/agents/*/project",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        DELIVERY_LEDGER,
        "/agents/*/session",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        DELIVERY_LEDGER,
        "/agents/*/instance",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        DELIVERY_LEDGER,
        "/spawns/*/machine",
        Mechanism::Rewritten,
        Moves::Whole,
    ),
    // A plan step's spawn names the main's session, which is on a machine.
    // Written only by builds that have node ids.
    (
        DELIVERY_LEDGER,
        "/spawns/*/plan/parent_session/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    // A promotion task names its card by number, which no change of a
    // machine's id touches.
    (
        DELIVERY_LEDGER,
        "/spawns/*/task/target",
        Mechanism::Owned,
        Moves::Whole,
    ),
    (
        DELIVERY_LEDGER,
        "/spawns/*/repo",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        DELIVERY_LEDGER,
        "/spawns/*/path",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        DELIVERY_LEDGER,
        "/spawns/*/requested_path",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        DELIVERY_LEDGER,
        "/spawns/*/pane",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        PROJECT_MEMORY,
        "projects.device_id, every project_id column",
        Mechanism::Rewritten,
        Moves::Whole,
    ),
    (
        SESSION_SEARCH,
        "policy.project",
        Mechanism::Rewritten,
        Moves::Whole,
    ),
    (
        LINKS,
        "projects.device and projects.key, prs.project, worktrees.project, every device column",
        Mechanism::Rewritten,
        Moves::Whole,
    ),
    (
        LINKS,
        "meta listed_at, refused_since and each :<device>, pr_issues.issue `local:<root>#n`, paths and cwds",
        Mechanism::Owned,
        Moves::Whole,
    ),
    (
        FACTORY,
        "factories.data node, tasks.data worker.node (`None` is the owner's)",
        Mechanism::Owned,
        Moves::Whole,
    ),
    (
        FACTORY,
        "tasks.data worker.pane and producer_pane",
        Mechanism::Owned,
        Moves::Whole,
    ),
    (
        "github-snapshot.json",
        "/projects/*/root_path",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (
        LOCAL_ISSUES,
        "/projects/{key}",
        Mechanism::Owned,
        Moves::OwnPath("devices"),
    ),
    (
        LOCAL_ISSUES,
        "/devices/{key}",
        Mechanism::Rewritten,
        Moves::OwnPath("projects"),
    ),
    // A mission's project, its checkout and its nodes' paths are paths
    // beside its `device_id`, and its workers are ledger ids: they stay. A
    // node's remote check folder and a handover name their machine.
    (
        MISSIONS,
        "/missions/*/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        MISSIONS,
        "/missions/*/workspace_id",
        Mechanism::Owned,
        Moves::Registration,
    ),
    (
        MISSIONS,
        "/missions/*/conductor/actor/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        MISSIONS,
        "/missions/*/conductor/actor/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        MISSIONS,
        "/missions/*/conductor/session/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        MISSIONS,
        "/missions/*/nodes/*/remote_folder/0",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    // A node's check folder on another machine in a repository after its
    // first (PRD mission-multi-repo D-14).
    (
        MISSIONS,
        "/missions/*/nodes/*/more/*/remote_folder/0",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        MISSIONS,
        "/missions/*/handover/from/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        MISSIONS,
        "/missions/*/handover/from/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        COMPOSER_MARKS,
        "/marks/*/device_id",
        Mechanism::Rewritten,
        Moves::Device,
    ),
    (
        COMPOSER_MARKS,
        "/marks/*/pane_id",
        Mechanism::Owned,
        Moves::Pane,
    ),
    (
        COMPOSER_MARKS,
        "/marks/*/session",
        Mechanism::Owned,
        Moves::Stays,
    ),
    (HOOK_FACTS, "/panes/{key}", Mechanism::Owned, Moves::Pane),
    (INPUT_QUEUE, "/panes/{key}", Mechanism::Owned, Moves::Pane),
];

/// The rest of a state folder, which names no machine: the daemon's own
/// files, phone pairing, pane credentials, attachments, label generators,
/// Workspace bridges, logs, and this conversion's own files. A file in the
/// folder that is neither here nor in `KEYS` fails the contract test.
pub const UNBOUND: &[&str] = &[
    hide_kit::layout::PRODUCT_ANALYTICS_ID,
    "hided.json",
    "hided.lock",
    "connect.lock",
    "host-id",
    "mobile.json",
    "phones.json",
    "mobile-views.json",
    hide_kit::layout::ACCESS_STORE,
    hide_kit::layout::AUTOMATIONS_STORE,
    "pane-capabilities",
    hide_kit::layout::SCREEN_ATTACHMENTS,
    hide_kit::layout::DESK_ATTACHMENTS,
    hide_kit::layout::INPUT_ATTACHMENTS,
    "TerminalClipboard",
    // Device generator locks before they moved to each device's node.
    "label-generators",
    "workspace-bridges",
    "Logs",
    MARKER_FILE,
    BACKUP_DIR,
    // The plan of a device renaming in progress (`devices`).
    devices::JOURNAL,
    // What a core move before 1.2.0 left (`hide_kit::layout`); no build
    // moves a core now.
    "move-staging",
    "move-incoming",
    "moved-out",
    "core-move.json",
    "core-move-abandoned.json",
    "core-handover.json",
    "core-placement.json",
    // The lock an update of the core holds
    // (`hide_kit::layout::core_update_lock`).
    "core-handover.lock",
];

/// `node.json`: the node that owns every unqualified key in this folder,
/// whichever machine runs the core that reads it.
#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Marker {
    pub(crate) version: u32,
    pub(crate) node: String,
}

/// Why the daemon cannot start on this state folder.
#[derive(Debug, Eq, PartialEq)]
pub struct Refusal {
    pub file: PathBuf,
    pub reason: String,
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "the stored state in {} could not be converted for this machine: {}",
            self.file.display(),
            self.reason
        )
    }
}

/// What a conversion changed, for the daemon's diagnostic record.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct Outcome {
    pub files: Vec<String>,
    pub projects: usize,
    /// Project ids recorded as moved, for the old search file's retention.
    pub retention_rows: usize,
}

/// Converts the state folder at `state_dir` for `node`, with its Project
/// Memory database, the one store the core reads and writes and the agent
/// hooks ask the core for.
pub fn convert(state_dir: &Path, node: &NodeId) -> Result<Outcome, Refusal> {
    // With the name its original is kept under.
    let memory_paths = [(state_dir.join(PROJECT_MEMORY), PROJECT_MEMORY)];
    let marker_path = state_dir.join(MARKER_FILE);
    let refuse = |file: &Path, reason: String| Refusal {
        file: file.to_path_buf(),
        reason,
    };
    let marker = read_marker(&marker_path).map_err(|reason| refuse(&marker_path, reason))?;
    match &marker {
        Some(owner) if owner != node.as_str() => {
            return Err(refuse(
                &marker_path,
                format!(
                    "this folder's unqualified keys belong to node {owner}, not to this \
                     machine ({node}); a core that reads another node's state is not \
                     supported yet, so start this machine with its own state folder or \
                     run the folder on node {owner}"
                ),
            ));
        }
        _ => {}
    }

    // A store the conversion would push past its loader's limit stops the
    // start before anything is written, so every file stays as it was (B2).
    // Only stores whose converter reads no project id have a limit, so the
    // check needs none of the pairs found below.
    for (file, version_key, versions, convert) in JSON_STORES {
        let limit = stored_limit(file);
        if limit == usize::MAX {
            continue;
        }
        let Some((path, mut value)) = convertible(state_dir, file, false)
            .map_err(|reason| refuse(&state_dir.join(file), reason))?
        else {
            continue;
        };
        if !current(&value, version_key, versions) {
            continue;
        }
        if convert(&mut value, node.as_str(), &BTreeMap::new()) {
            let bytes =
                serde_json::to_vec(&value).map_err(|error| refuse(&path, error.to_string()))?;
            if bytes.len() > limit {
                return Err(refuse(
                    &path,
                    format!(
                        "converted, it would be {} bytes, over the {limit} bytes its loader \
                         reads; start the previous build once so its retention trims the \
                         file, or move the file aside to start without it",
                        bytes.len()
                    ),
                ));
            }
        }
    }

    let mut outcome = Outcome::default();
    let backup = Backup::new(state_dir, marker.is_none());
    let mut project_pairs: Vec<(String, String)> = Vec::new();

    for (path, kept_as) in &memory_paths {
        if !path.is_file() {
            continue;
        }
        let moved =
            convert_memory(path, kept_as, node, &backup).map_err(|reason| refuse(path, reason))?;
        if moved > 0 {
            outcome.files.push(path.display().to_string());
            outcome.projects += moved;
        }
        // The pairs come from the node's Projects as they are now, not from
        // the ones this start moved, so a start retried after a later store
        // failed still re-keys the rows of a Project no folder registers.
        for root in memory_roots(path, node).map_err(|reason| refuse(path, reason))? {
            let pair = (
                hide_project::project_id(LEGACY, Path::new(&root)),
                hide_project::project_id(node.as_str(), Path::new(&root)),
            );
            if !project_pairs.contains(&pair) {
                project_pairs.push(pair);
            }
        }
    }

    // Project ids are a digest of device and root. The roots a Project was
    // known by are the Memory store's and the registered folders'.
    let core_state_path = state_dir.join(CORE_STATE);
    if let Some(value) =
        read_json(&core_state_path).map_err(|reason| refuse(&core_state_path, reason))?
    {
        for path in registered_paths(&value, node) {
            if let Ok(identity) = hide_project::resolve(Path::new(&path), LEGACY) {
                let pair = (
                    identity.id,
                    hide_project::project_id(node.as_str(), &identity.root),
                );
                if !project_pairs.contains(&pair) {
                    project_pairs.push(pair);
                }
            }
        }
    }
    let project_ids: BTreeMap<String, String> = project_pairs.iter().cloned().collect();

    for (file, version_key, versions, convert) in JSON_STORES {
        let Some((path, mut value)) = convertible(state_dir, file, true)
            .map_err(|reason| refuse(&state_dir.join(file), reason))?
        else {
            continue;
        };
        if !current(&value, version_key, versions) {
            continue;
        }
        if convert(&mut value, node.as_str(), &project_ids) {
            let kept_as = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| (*file).to_owned());
            backup
                .copy(&path, &kept_as)
                .map_err(|reason| refuse(&path, reason))?;
            write_store(&path, &value).map_err(|reason| refuse(&path, reason))?;
            outcome.files.push(path.display().to_string());
        }
    }

    let links = hide_kit::layout::links_store(state_dir);
    // The retention the old session search file names follows each Project
    // only while that file exists.
    let retention: &[(String, String)] = if state_dir.join(SESSION_SEARCH).is_file() {
        &project_pairs
    } else {
        &[]
    };
    let (retention_rows, moved) =
        convert_links(&links, node, retention, &backup).map_err(|reason| refuse(&links, reason))?;
    outcome.retention_rows = retention_rows;
    if retention_rows > 0 || moved {
        outcome.files.push(links.display().to_string());
    }

    let marker = serde_json::to_vec(&Marker {
        version: MARKER_VERSION,
        node: node.to_string(),
    })
    .map_err(|error| refuse(&marker_path, error.to_string()))?;
    if read_marker(&marker_path).ok().flatten().as_deref() != Some(node.as_str()) {
        write(&marker_path, &marker).map_err(|reason| refuse(&marker_path, reason))?;
    }
    Ok(outcome)
}

/// The JSON store `file` of `state_dir` a conversion rewrites, where it is
/// kept and its value; `None` when there is none, or when its own loader is
/// left to refuse it, as a store of an unknown version is.
///
/// The delivery ledger is converted in its store and its old file is only
/// ever read (D-20, B27): with `import`, a folder an older build wrote is
/// imported into the store first, as the core's start would import it;
/// without, the check before anything is written reads the old file in
/// place. A ledger the import refuses is left to the core's start, which
/// refuses it again and keeps both files.
fn convertible(
    state_dir: &Path,
    file: &str,
    import: bool,
) -> Result<Option<(PathBuf, Value)>, String> {
    let limit = stored_limit(file);
    let path = state_dir.join(file);
    let store = store_path(state_dir, file);
    if store == path || !(import || store.exists()) {
        if over_limit(&path, limit) {
            return Ok(None);
        }
        return Ok(read_json(&path)?.map(|value| (path, value)));
    }
    if !store.exists() && (!path.exists() || over_limit(&path, limit)) {
        return Ok(None);
    }
    Ok(read_store(&store)
        .ok()
        .flatten()
        .map(|value| (store, value)))
}

type JsonConverter = fn(&mut Value, &str, &BTreeMap<String, String>) -> bool;

/// The size a store's own loader refuses beyond: the node id is longer than
/// `local`, so a store near its limit could otherwise convert into one its
/// loader would then refuse on every start.
fn stored_limit(file: &str) -> usize {
    match file {
        DELIVERY_LEDGER => crate::delivery::FILE_LIMIT,
        _ => usize::MAX,
    }
}

/// Each JSON store, the field that names its version, and the versions this
/// build reads. A file of any other version, or with none, is left as it is
/// for its own loader, which reports it or keeps it aside byte for byte.
const JSON_STORES: &[(&str, &str, &[u64], JsonConverter)] = &[
    (CORE_STATE, "schema_version", &[1], convert_core_state),
    (
        WORKSPACE_VIEWS,
        "schema_version",
        &[1, 2, 3],
        convert_workspace_views,
    ),
    (LABELS, "version", &[1], convert_labels),
    (DELIVERY_LEDGER, "version", &[1], convert_delivery_ledger),
];

/// Whether the store is one of the versions this build converts.
fn current(value: &Value, version_key: &str, versions: &[u64]) -> bool {
    value
        .get(version_key)
        .and_then(Value::as_u64)
        .is_some_and(|version| versions.contains(&version))
}

/// Whether the file is already larger than its loader reads.
fn over_limit(path: &Path, limit: usize) -> bool {
    std::fs::metadata(path).is_ok_and(|metadata| metadata.len() > limit as u64)
}

pub(crate) fn read_marker(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<Marker>(&bytes)
            .map_err(|error| format!("node.json is not readable: {error}"))
            .and_then(|marker| {
                if marker.version == MARKER_VERSION {
                    Ok(Some(marker.node))
                } else {
                    Err(format!("node.json version {} is not known", marker.version))
                }
            }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// A store's JSON, or `None` when there is no file. A file that does not
/// parse is left to its own loader, which already handles a damaged store,
/// and is not converted.
pub(crate) fn read_json(path: &Path) -> Result<Option<Value>, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// Each mission's file in the mission folder of `state_dir`, by its name
/// in the folder, in name order; none without the folder.
pub(crate) fn mission_files(state_dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let dir = state_dir.join(MISSIONS_DIR);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".json") {
            files.push((format!("{MISSIONS_DIR}/{name}"), entry.path()));
        }
    }
    files.sort();
    Ok(files)
}

/// The file that holds the JSON store `KEYS` names `file` in `dir`: the
/// delivery ledger's is its store.
pub(crate) fn store_path(dir: &Path, file: &str) -> PathBuf {
    if file == DELIVERY_LEDGER {
        dir.join(DELIVERY_STORE)
    } else {
        dir.join(file)
    }
}

fn holds_delivery_store(path: &Path) -> bool {
    path.file_name() == Some(std::ffi::OsStr::new(DELIVERY_STORE))
}

/// A store at `path` ([`store_path`]) as its rewrites read it: the delivery
/// ledger in its JSON file's shape (`delivery::store::read_value`), any other
/// as [`read_json`] reads it.
pub(crate) fn read_store(path: &Path) -> Result<Option<Value>, String> {
    if holds_delivery_store(path) {
        crate::delivery::store::read_value(path)
            .map_err(|code| format!("the delivery ledger does not open: {code}"))
    } else {
        read_json(path)
    }
}

/// Keeps `value`, a rewrite of what [`read_store`] read, at `path`.
pub(crate) fn write_store(path: &Path, value: &Value) -> Result<(), String> {
    if holds_delivery_store(path) {
        crate::delivery::store::write_value(path, value)
            .map_err(|code| format!("the delivery ledger was not kept: {code}"))
    } else {
        write(
            path,
            &serde_json::to_vec(value).map_err(|error| error.to_string())?,
        )
    }
}

/// Copies the store at `path` to `destination` as it stands: the delivery
/// ledger's with every committed row, any other file as it is.
fn copy_store(path: &Path, destination: &Path) -> Result<(), String> {
    if holds_delivery_store(path) {
        crate::delivery::store::copy(path, destination)
            .map_err(|code| format!("the delivery ledger was not copied: {code}"))
    } else {
        std::fs::copy(path, destination)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    hide_platform::fs::atomic::write_file(path, bytes, hide_platform::fs::Access::Private)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// The folders this machine's registrations name: their Projects' roots.
/// The folders registered on this machine, under either name, so a start
/// retried after the file was converted still finds them.
fn registered_paths(core_state: &Value, node: &NodeId) -> Vec<String> {
    core_state
        .get("workspace_registrations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|row| {
            row.get("device_id")
                .and_then(Value::as_str)
                .is_none_or(|device| device == LEGACY || device == node.as_str())
        })
        .filter_map(|row| row.get("path").and_then(Value::as_str).map(str::to_owned))
        .collect()
}

/// Sets `slot` to `node` when it holds the legacy id.
fn rewrite(slot: Option<&mut Value>, node: &str) -> bool {
    match slot {
        Some(value) if value.as_str() == Some(LEGACY) => {
            *value = Value::String(node.to_owned());
            true
        }
        _ => false,
    }
}

fn each<'a>(value: &'a mut Value, key: &str) -> impl Iterator<Item = &'a mut Value> {
    value
        .get_mut(key)
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
}

/// Renames the object key `"local"` to `node`. When both exist, an object or
/// a list takes the legacy entries the node's lacks, and any other value the
/// node wrote since stands.
fn rename_key(object: Option<&mut Value>, node: &str) -> bool {
    let Some(map) = object.and_then(Value::as_object_mut) else {
        return false;
    };
    let Some(legacy) = map.remove(LEGACY) else {
        return false;
    };
    match map.get_mut(node) {
        Some(Value::Object(current)) => {
            if let Value::Object(legacy) = legacy {
                for (key, entry) in legacy {
                    current.entry(key).or_insert(entry);
                }
            }
        }
        // An expanded-paths list keeps the paths of both.
        Some(Value::Array(current)) => {
            if let Value::Array(legacy) = legacy {
                let mut held: HashSet<String> = current.iter().map(Value::to_string).collect();
                current.extend(
                    legacy
                        .into_iter()
                        .filter(|entry| held.insert(entry.to_string())),
                );
            }
        }
        // A value the node wrote since is the newer one.
        Some(_) => {}
        None => {
            map.insert(node.to_owned(), legacy);
        }
    }
    true
}

/// The device the cards under `key` name: a 보기 slot's `items`, or the
/// `cards` of slot cards moving to their pane's desk.
fn rewrite_card_devices(holder: &mut Value, key: &str, node: &str) -> bool {
    let mut changed = false;
    for item in each(holder, key) {
        changed |= rewrite(
            item.get_mut("session")
                .and_then(|session| session.get_mut("device_id")),
            node,
        );
    }
    changed
}

fn convert_core_state(value: &mut Value, node: &str, _projects: &BTreeMap<String, String>) -> bool {
    let mut changed = false;
    for row in each(value, "workspace_registrations") {
        match row.get_mut("device_id") {
            // A registration from before devices existed names this machine.
            None => {
                if let Some(row) = row.as_object_mut() {
                    row.insert("device_id".to_owned(), Value::String(node.to_owned()));
                    changed = true;
                }
            }
            slot => changed |= rewrite(slot, node),
        }
    }
    changed |= rewrite(value.get_mut("focused_device_id"), node);
    for device in each(value, "expanded_inactive_project_device_ids") {
        changed |= rewrite(Some(device), node);
    }
    // A list that already named the node holds it once.
    if let Some(devices) = value
        .get_mut("expanded_inactive_project_device_ids")
        .and_then(Value::as_array_mut)
    {
        let mut seen = HashSet::new();
        devices.retain(|device| seen.insert(device.to_string()));
    }
    for row in each(value, "recent_checkouts") {
        changed |= rewrite(row.get_mut("device_id"), node);
    }
    for row in each(value, "home_retire") {
        changed |= rewrite(row.get_mut("device_id"), node);
    }
    // The front slot and each other pane's.
    if let Some(detail) = value.get_mut("detail") {
        changed |= rewrite_card_devices(detail, "items", node);
    }
    for held in each(value, "detail_panes") {
        if let Some(slot) = held.get_mut("slot") {
            changed |= rewrite_card_devices(slot, "items", node);
        }
    }
    for moving in each(value, "moving_cards") {
        changed |= rewrite_card_devices(moving, "cards", node);
    }
    changed |= rename_key(value.get_mut("device_expanded_paths"), node);
    for fold in each(value, "session_open_folds") {
        for prefix in ["cleanup", "no_agents"] {
            if fold.as_str() == Some(&format!("{prefix}/{LEGACY}")) {
                *fold = Value::String(format!("{prefix}/{node}"));
                changed = true;
            }
        }
    }
    if let Some(dormant) = value
        .get_mut("agent_sleep")
        .and_then(|sleep| sleep.get_mut("dormant"))
        .and_then(Value::as_object_mut)
    {
        for record in dormant.values_mut() {
            changed |= rewrite(record.get_mut("node_id"), node);
        }
    }
    if let Some(archive) = value
        .get_mut("session_archive")
        .and_then(Value::as_object_mut)
    {
        for record in archive.values_mut() {
            for member in each(record, "members") {
                changed |= rewrite(member.get_mut("machine"), node);
                changed |= rewrite(
                    member
                        .get_mut("registration")
                        .and_then(|registration| registration.get_mut("actor"))
                        .and_then(|actor| actor.get_mut("device_id")),
                    node,
                );
            }
        }
    }
    changed
}

fn convert_workspace_views(value: &mut Value, node: &str, _: &BTreeMap<String, String>) -> bool {
    let mut changed = false;
    for row in each(value, "workspaces") {
        changed |= rewrite(row.get_mut("device_id"), node);
        changed |= each_opener(row, &mut |device| rewrite(Some(device), node));
        if let Some(feedback) = row.get_mut("feedback") {
            for comment in each(feedback, "comments") {
                changed |= rewrite(
                    comment
                        .get_mut("recipient")
                        .and_then(|recipient| recipient.get_mut("device_id")),
                    node,
                );
                changed |= rewrite(
                    comment
                        .get_mut("shot")
                        .and_then(|shot| shot.get_mut("node")),
                    node,
                );
            }
            for send in each(feedback, "waiting") {
                changed |= rewrite(
                    send.get_mut("to").and_then(|to| to.get_mut("device_id")),
                    node,
                );
            }
        }
    }
    changed
}

/// Calls `change` with every View opener's machine in one Workspace's
/// layouts, at any depth: the agent that opened a View last (`opener`) and
/// every session that opened it (`openers`, PRD session-files D-10).
pub(crate) fn each_opener(view: &mut Value, change: &mut dyn FnMut(&mut Value) -> bool) -> bool {
    fn walk(value: &mut Value, change: &mut dyn FnMut(&mut Value) -> bool) -> bool {
        match value {
            Value::Object(map) => {
                let mut changed = false;
                for (key, entry) in map.iter_mut() {
                    if key == "opener" {
                        if let Some(device) = entry.get_mut("device_id") {
                            changed |= change(device);
                        }
                    } else if key == "openers" {
                        for opener in entry.as_array_mut().into_iter().flatten() {
                            if let Some(device) = opener.get_mut("device_id") {
                                changed |= change(device);
                            }
                        }
                    } else {
                        changed |= walk(entry, change);
                    }
                }
                changed
            }
            Value::Array(items) => items
                .iter_mut()
                .fold(false, |changed, item| walk(item, change) | changed),
            _ => false,
        }
    }
    // An older file's one View list, or each tray and the Views on no tray
    // (PRD lane-desk-pair-view D-06, D-19).
    ["view_layout", "trays", "shelf"]
        .into_iter()
        .fold(false, |changed, key| {
            view.get_mut(key).is_some_and(|layout| walk(layout, change)) | changed
        })
}

fn convert_labels(value: &mut Value, node: &str, _: &BTreeMap<String, String>) -> bool {
    rename_key(value.get_mut("targets"), node)
}

fn convert_delivery_ledger(value: &mut Value, node: &str, _: &BTreeMap<String, String>) -> bool {
    let mut changed = false;
    let actor = |actor: Option<&mut Value>| {
        rewrite(actor.and_then(|actor| actor.get_mut("device_id")), node)
    };
    for letter in each(value, "letters") {
        changed |= actor(letter.get_mut("sender"));
        changed |= actor(letter.get_mut("recipient"));
        changed |= actor(
            letter
                .get_mut("watch_warning")
                .and_then(|warning| warning.get_mut("target")),
        );
    }
    for watch in each(value, "watches") {
        changed |= actor(watch.get_mut("parent"));
        changed |= actor(watch.get_mut("target"));
    }
    for agent in each(value, "agents") {
        changed |= rewrite(agent.get_mut("machine"), node);
        changed |= rewrite(agent.get_mut("native_machine"), node);
        changed |= actor(agent.get_mut("actor"));
    }
    for spawn in each(value, "spawns") {
        changed |= rewrite(spawn.get_mut("machine"), node);
    }
    for wait in each(value, "identity_waits") {
        changed |= rewrite(wait.get_mut("machine"), node);
    }
    changed
}

/// A store that does not open is left to Project Memory, which already
/// reports a damaged store as unavailable; only a readable store that fails
/// to convert stops the start.
fn convert_memory(
    path: &Path,
    kept_as: &str,
    node: &NodeId,
    backup: &Backup,
) -> Result<usize, String> {
    let Ok(store) = crate::runtime::memory::open_memory_store(path) else {
        return Ok(0);
    };
    let pending: bool = store
        .has_device(LEGACY)
        .map_err(|error| error.to_string())?;
    if !pending {
        return Ok(0);
    }
    backup.copy_with(kept_as, |destination| {
        store
            .copy_to(destination)
            .map_err(|error| error.to_string())
    })?;
    store
        .convert_device(LEGACY, node.as_str())
        .map(|moved| moved.len())
        .map_err(|error| error.to_string())
}

/// The roots of the node's Projects in a Memory store; none when the store
/// does not open, which Project Memory reports on its own.
fn memory_roots(path: &Path, node: &NodeId) -> Result<Vec<String>, String> {
    let Ok(store) = crate::runtime::memory::open_memory_store(path) else {
        return Ok(Vec::new());
    };
    store
        .roots_of_device(node.as_str())
        .map_err(|error| error.to_string())
}

/// Records each `(old, new)` project id of `retention` in the link record,
/// so the retention the old session search file names under `old` follows
/// the project (`links::store::policies`), and moves the rows of the
/// machine's old name to `node`. Answers how many aliases changed and
/// whether rows moved. The session search file itself is only ever read
/// (D-20).
///
/// The record is copied into the backup only when one of the two will
/// change a row, as the store answers before anything is written, so a
/// start that changes nothing copies nothing (with-hide/hide#3154). It is
/// rebuilt from session files and GitHub, but its copy keeps the closed
/// links only it remembers.
///
/// With no retention to record, the record opens as its worker opens it:
/// one of a newer schema, or one that does not open, is left for the worker
/// to report, and a damaged one is set aside and made again, as the worker
/// would on its own start. Retention to record refuses a record that does
/// not open.
fn convert_links(
    path: &Path,
    node: &NodeId,
    retention: &[(String, String)],
    backup: &Backup,
) -> Result<(usize, bool), String> {
    let mut store = if retention.is_empty() {
        if !path.is_file() {
            return Ok((0, false));
        }
        let Ok((store, _)) = crate::links::store::LinkStore::open(path) else {
            return Ok((0, false));
        };
        store
    } else {
        crate::links::store::LinkStore::open(path)?.0
    };
    let aliases = store.retention_pending(retention)?;
    let rows = store.has_device(LEGACY)?;
    if !aliases && !rows {
        return Ok((0, false));
    }
    backup.copy_with(LINKS, |destination| store.copy_to(destination))?;
    let aliased = if aliases {
        store.alias_retention(retention)?
    } else {
        0
    };
    if rows {
        store.convert_device(LEGACY, node.as_str())?;
    }
    Ok((aliased, rows))
}

/// How many folders `node-migration-backup/` keeps (docs/CODE_REVIEW.md,
/// Reviewing a cap).
/// - Counts: the folders Hide made there, named `<unix ms>` by a conversion
///   or [`RENAMING_BACKUP`]`<unix ms>` by a renaming ([`made_at`]), each made
///   only by a start that changed a store; any other name is not Hide's, is
///   never counted and never removed.
/// - In use, never removed: the folder being written, the one an unfinished
///   renaming plan names (`device-ids.json`), and the newest conversion
///   folder, which a resumed conversion writes into and an older app needs
///   to go back. The rest are finished and age by their name's time.
/// - Full: a start's first look ([`Backup::new`]) and the making of a folder,
///   a conversion's or a renaming's ([`Backup::copy_with`]), remove the
///   oldest finished folders first until the ones in use fit, the one being
///   made among them; a start that only looks reserves nothing. Each removal
///   is logged (`node_migration.backup_removed`), and a folder that cannot be
///   removed, a listing or a plan that cannot be read, is logged
///   (`node_migration.backup_trim_failed`) and the start goes on; a plan
///   that cannot be read keeps every folder.
/// - Filled by `backups_past_the_cap_go_oldest_first_and_a_plan_keeps_its_own`,
///   `a_start_that_converts_and_renames_keeps_the_cap`,
///   `a_renaming_keeps_the_resumed_conversion_folder` and
///   `a_backup_folder_that_cannot_be_listed_is_logged_and_left`.
const BACKUPS_KEPT: usize = 3;

/// The start of a renaming's backup folder name, before its time.
pub(crate) const RENAMING_BACKUP: &str = "device-ids-";

/// The time a backup folder Hide made is named with, or `None` for a name
/// Hide does not make: only `<digits>` or [`RENAMING_BACKUP`]`<digits>`.
fn made_at(name: &str) -> Option<u128> {
    let digits = name.strip_prefix(RENAMING_BACKUP).unwrap_or(name);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// `node-migration-backup/<started-at>/`, made on the first file it copies.
/// A start that resumes a conversion an earlier start left unfinished (no
/// `node.json` yet) keeps its originals in that start's folder, and a store
/// already copied there is not copied again, so a start retried after a
/// failure adds no copies (engineering principle 15). At most
/// [`BACKUPS_KEPT`] folders stay.
struct Backup {
    directory: PathBuf,
}

impl Backup {
    fn new(state_dir: &Path, unfinished: bool) -> Self {
        let root = state_dir.join(BACKUP_DIR);
        let earlier = unfinished
            .then(|| std::fs::read_dir(&root).ok())
            .flatten()
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse::<u128>().ok())
            .max();
        let started = earlier.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_millis())
                .unwrap_or_default()
        });
        let backup = Self {
            directory: root.join(started.to_string()),
        };
        backup.trim(false);
        backup
    }

    /// The cap's one policy: removes the oldest finished folders, oldest
    /// first, until the ones in use fit under [`BACKUPS_KEPT`], this one
    /// among them when it is there or `making` it.
    fn trim(&self, making: bool) {
        let failed = |reason: String| {
            crate::diagnostic!(serde_json::json!({
                "component": "node_migration",
                "kind": "node_migration.backup_trim_failed",
                "reason": reason,
            }));
        };
        let (Some(root), Some(own)) = (
            self.directory.parent(),
            self.directory.file_name().and_then(|name| name.to_str()),
        ) else {
            return;
        };
        let Some(state_dir) = root.parent() else {
            return;
        };
        let plan = match devices::plan_backup(state_dir) {
            Ok(plan) => plan,
            Err(reason) => return failed(format!("the renaming plan is unreadable: {reason}")),
        };
        let entries = match std::fs::read_dir(root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(error) => return failed(format!("the backup folder is unreadable: {error}")),
        };
        // A listing cut short could hide the newest conversion folder or
        // miscount the cap, so a failed entry stops the trim.
        let entries = match entries.collect::<Result<Vec<_>, _>>() {
            Ok(entries) => entries,
            Err(error) => return failed(format!("the backup folder's listing failed: {error}")),
        };
        let mut hide_made: Vec<(u128, PathBuf, String)> = entries
            .into_iter()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                Some((made_at(&name)?, entry.path(), name))
            })
            .collect();
        let newest_conversion = hide_made
            .iter()
            .filter(|(_, _, name)| !name.starts_with(RENAMING_BACKUP))
            .max_by_key(|(at, _, _)| *at)
            .map(|(_, _, name)| name.clone());
        let mut in_use: Vec<&str> = Vec::new();
        if making || hide_made.iter().any(|(_, _, name)| name == own) {
            in_use.push(own);
        }
        for name in [plan.as_deref(), newest_conversion.as_deref()]
            .into_iter()
            .flatten()
        {
            if !in_use.contains(&name) {
                in_use.push(name);
            }
        }
        let in_use: Vec<String> = in_use.into_iter().map(str::to_owned).collect();
        hide_made.retain(|(_, _, name)| !in_use.contains(name));
        hide_made.sort_by_key(|(at, _, _)| *at);
        let over = hide_made
            .len()
            .saturating_sub(BACKUPS_KEPT.saturating_sub(in_use.len()));
        for (_, path, name) in hide_made.into_iter().take(over) {
            match std::fs::remove_dir_all(&path) {
                Ok(()) => crate::diagnostic!(serde_json::json!({
                    "component": "node_migration",
                    "kind": "node_migration.backup_removed",
                    "folder": name,
                    "kept": BACKUPS_KEPT,
                })),
                Err(error) => failed(format!("{name} could not be removed: {error}")),
            }
        }
    }

    fn copy(&self, path: &Path, kept_as: &str) -> Result<(), String> {
        self.copy_with(kept_as, |destination| copy_store(path, destination))
    }

    /// Keeps the original as `kept_as`, written under a temporary name and
    /// renamed, so a copy cut short is never taken for a kept original.
    fn copy_with(
        &self,
        kept_as: &str,
        copy: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        let destination = self.directory.join(kept_as);
        if destination.exists() {
            return Ok(());
        }
        // The folder written now counts against the cap before it is made.
        self.trim(true);
        hide_platform::fs::private::create_dir_all(&self.directory)
            .map_err(|error| format!("the backup folder could not be made: {error}"))?;
        let partial = self.directory.join(format!(".{kept_as}.partial"));
        let _ = std::fs::remove_file(&partial);
        copy(&partial).map_err(|error| format!("the backup copy failed: {error}"))?;
        hide_platform::fs::private::restrict_to_owner(&partial)
            .map_err(|error| format!("the backup copy could not be made private: {error}"))?;
        std::fs::rename(&partial, &destination)
            .map_err(|error| format!("the backup copy could not be kept: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NODE: &str = "8f1c2d3e-4a5b-4c6d-8e7f-90a1b2c3d4e5";

    fn node() -> NodeId {
        NodeId::parse(NODE).unwrap()
    }

    /// A state folder as the build before node ids left it, with a value at
    /// every key `KEYS` names.
    struct Legacy {
        _dir: tempfile::TempDir,
        state: PathBuf,
        project: PathBuf,
        old_project: String,
    }

    /// One more field on a fixture whose `json!` is already at the macro's
    /// recursion limit.
    trait TapInsert {
        fn tap_insert(self, key: &str, value: Value) -> Value;
    }

    impl TapInsert for Value {
        fn tap_insert(mut self, key: &str, value: Value) -> Value {
            self.as_object_mut().unwrap().insert(key.to_owned(), value);
            self
        }
    }

    fn legacy() -> Legacy {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        let project = dir.path().join("projects/alpha");
        for path in [&state, &project] {
            std::fs::create_dir_all(path).unwrap();
        }
        let project = hide_platform::fs::identity::canonical(&project).unwrap();
        let root = project.to_string_lossy().into_owned();
        let old_project = hide_project::resolve(&project, LEGACY).unwrap().id;
        let write = |name: &str, value: Value| {
            std::fs::write(state.join(name), serde_json::to_vec(&value).unwrap()).unwrap();
        };
        let archive = json!({"archive-1": {"project_root": root, "members": [{
            "machine": "local", "pane_id": "w1:p6", "checkout_path": root, "cwd": root,
            "resume": {"state": "done", "pane_id": "w1:p7"},
            "registration": {"id": "agent-1", "actor": {"pane_id": "w1:p6", "name": "a", "kind": "claude", "device_id": "local"}},
        }]}});
        write(
            CORE_STATE,
            json!({
                "schema_version": 1,
                "workspace_registrations": [
                    {"id": "workspace:a", "label": "alpha", "path": root, "device_id": "local", "primary_checkout_id": "workspace:a:checkout:1"},
                    {"id": "workspace:b", "label": "old", "path": "/gone/old"},
                    {"id": "remote:mini:project:p", "label": "mini", "path": "/srv/p", "device_id": "mini"},
                ],
                "focused_device_id": "local",
                "expanded_inactive_project_device_ids": ["local", "mini"],
                "recent_checkouts": [{"device_id": "local", "checkout_id": "workspace:a:checkout:1", "device_name": "This Mac", "path": root}],
                "device_registrations": [{"id": "mini", "label": "Mac mini", "ssh_alias": "mini"}],
                "device_expanded_paths": {"local": ["/x"], "mini": ["/srv/p"]},
                "resolved_sessions": {"w1:p1": {"at_unix_ms": 1}},
                "revisit_sessions": {"w1:p1": {"starred_at_unix_ms": 1, "session": "s"}},
                "session_resolution_inputs": {"w1:p1": 1},
                "session_collapsed_checkout_ids": ["workspace:a:checkout:1"],
                "session_open_folds": ["workspace:a", "cleanup/local"],
                "factory_secretary_pane": "w1:p3",
                "selected_pane_id": "w1:p1",
                "expanded_agent_pane_ids": ["w1:p1"],
                "sessions_expanded_agent_pane_ids": ["w1:p1"],
                "detail": {"items": [
                    {"kind": "pull_request", "workspace_id": "workspace:a", "number": 7},
                    {"kind": "record", "session": {"device_id": "local", "agent": "claude", "session_id": "s"}},
                    {"kind": "remains", "workspace_id": "workspace:a", "checkout_id": "workspace:a:checkout:1"},
                ], "shown": true},
                "sidebar_project": {"device_id": NODE, "workspace_id": "workspace:a"},
                "overview_graph": {
                    "focus": "turn", "include_resting": true,
                    "hidden_projects": [{"device_id": NODE, "workspace_id": "workspace:a"}],
                    "folded_projects": [{"device_id": "mini", "workspace_id": "remote:mini:project:p"}],
                    "team_folds": [{"session": {"device_id": NODE, "pane_id": "w1:p1", "session": "d"}, "folded": true}],
                    "project_places": [{"scope": {"kind": "project", "device_id": NODE, "workspace_id": "workspace:a"}, "key": {"device_id": NODE, "workspace_id": "workspace:a"}, "x": 1.0, "y": 2.0}],
                    "session_places": [{"scope": {"kind": "project", "device_id": NODE, "workspace_id": "workspace:a"}, "key": {"device_id": NODE, "pane_id": "w1:p1", "session": "d"}, "x": 1.0, "y": 2.0}],
                },
                "recent_pane_ids": ["w1:p1", "remote:mini:pane:w2:p1"],
                "pane_text_scales": {"w1:p1": 1.2},
                "pane_read_records": {"w1:p1": {"seen_at_unix_ms": 1, "descendant_signals": [{"pane_id": "w1:p4"}]}},
                "pane_completions": {"w1:p1": {"session": "s", "server": "m", "state_change_seq": 4}},
                "pane_launches": {"w1:p1": {"kind": "claude", "choice": {"effort": "high"}, "session": "s"}},
                "request_verbs": {"w1:p1": "review"},
                "pane_terminal_sizes": {"w1:p1": {"cols": 80, "rows": 24}},
                "agent_sleep": {
                    "stamps": {"w1:p1": {}},
                    "records": {"w1:p1": {"parent_pane_id": "w1:p0", "fork_source": ["w1:p9", null], "cwd": root}},
                    "dormant": {"sleep-1": {"node_id": "local", "old_pane_id": "w1:p5", "cwd": root}},
                },
                "session_archive": archive,
                "expanded_paths": [root],
                "operator_tab_names": {"w1:t1": "review"},
                "project_base_branches": {root.clone(): "main"},
                "project_issue_sources": {root.clone(): "github"},
                "project_settings": {
                    crate::project_settings::key(NODE, &root): {
                        "version": 1, "device_id": NODE, "root": root,
                        "repository": {"mode": "auto"}, "new_work": "worktree"
                    }
                },
                "expanded_inactive_checkout_project_paths": [root],
                "folded_guest_work": [{"device_id": "macbook", "folder": root}],
                "selected_path": root,
                "focused_checkout_id": "workspace:a",
                "collapsed_workspace_ids": ["workspace:a"],
                "collapsed_checkout_ids": ["workspace:a"],
                "expanded_checkout_ids": ["workspace:a"],
            })
            .tap_insert(
                "stray_dismissals",
                json!({"workspace:a:checkout:1": {"head": "aaa", "at_unix_ms": 1}}),
            )
            .tap_insert(
                "home_retire",
                json!([{"device_id": "local", "registration_id": "workspace:a"}]),
            )
            .tap_insert("pinned_sessions", json!({"w1:p1": 1}))
            .tap_insert("add_project_folder", json!("/Users/me/work"))
            .tap_insert(
                "recent_places",
                json!([
                    {"kind": "pane", "pane_id": "w1:p1"},
                    {"kind": "mission", "mission_id": "mission-1"},
                    {"kind": "pane", "pane_id": "remote:mini:pane:w2:p1"},
                ]),
            )
            .tap_insert(
                "device_add_project_folders",
                json!({"mini": "/home/me/projects"}),
            )
            .tap_insert("detail_pane", json!("w1:p1"))
            .tap_insert(
                "detail_panes",
                json!([{"pane": "w1:p2", "slot": {"items": [
                    {"kind": "pull_request", "workspace_id": "workspace:a", "number": 7},
                    {"kind": "record", "session": {"device_id": "local", "agent": "claude", "session_id": "s"}},
                    {"kind": "remains", "workspace_id": "workspace:a", "checkout_id": "workspace:a:checkout:1"},
                ], "shown": false}}]),
            )
            .tap_insert(
                "moving_cards",
                json!([{"pane": "w1:p2", "cards": [
                    {"kind": "pull_request", "workspace_id": "workspace:a", "number": 7},
                    {"kind": "record", "session": {"device_id": "local", "agent": "claude", "session_id": "s"}},
                    {"kind": "remains", "workspace_id": "workspace:a", "checkout_id": "workspace:a:checkout:1"},
                ], "shown": true}]),
            )
            .tap_insert("agent_permissions", json!({"codex": {"mode": "ask"}}))
            .tap_insert(
                "device_agent_permissions",
                json!({"mini": {"claude-code": {"mode": "ask"}}}),
            ),
        );
        write(
            WORKSPACE_VIEWS,
            json!({"schema_version": 3, "workspaces": [
                {"device_id": "local", "path": root, "agent_layout": {"tabs": ["w1:t1"]},
                 "agent_groups": {
                    "next_id": 3, "selected": "g1", "drafts": ["draft:3"],
                    "items": [{"id": "g1", "name": "Review", "layout": {
                        "root": {"area": {"id": "a1", "active": "draft:3", "displays": [{"id": "w1:t2"}, {"id": "draft:3"}]}},
                        "active_area": "a1", "next_id": 2, "canvases": {"a1": "w1:tD"}
                    }}]
                 },
                 "agent_starts": {
                    "confirmed-start": {
                        "group_id": "g1", "area_id": "a1", "draft_tab_id": "draft:2",
                        "live_tab_id": "w1:t2", "pane_id": "w1:p2", "add_pane": false,
                        "marker": "confirmed-claim", "state": "ready", "agent_kind": null,
                        "agent_phase": null, "recorded_at": 1, "seen_in_topology": true
                    },
                    "awaiting-start": {
                        "group_id": "g1", "area_id": "a1", "draft_tab_id": "draft:3",
                        "live_tab_id": null, "pane_id": null, "add_pane": false,
                        "marker": "pending-claim", "state": "pending", "agent_kind": null,
                        "agent_phase": null, "recorded_at": 2, "seen_in_topology": false
                    }
                 },
                 "pane_moves": {"move-1": {
                    "request": {"request_id": "move-1", "workspace": {"device_id": NODE, "checkout_path": root},
                                "source": {"pane_id": "w1:p1", "tab_id": "w1:t1", "area_id": "a1"},
                                "destination": {"type": "pane", "tab_id": "w1:t2", "pane_id": "w1:p2", "area_id": "a1", "edge": "right"}},
                    "terminal_id": "term_1", "workspace_id": "w1", "phase": "completed", "started_at": 1,
                    "result_pane": "w1:p1", "result_tab": "w1:t3"}},
                 "tab_views": {"w1:t1": "d1"}, "view_layout": {"root": {"area": {"displays": [{"id": "d1", "opener": {"device_id": "local", "terminal_id": "t1"}}]}}},
                 "trays": [{"tab": "w1:t1", "shown": true, "layout": {"root": {"area": {"displays": [{"id": "d4", "opener": {"device_id": "local", "terminal_id": "t1"}}]}}}}],
                 "shelf": {"root": {"area": {"displays": [{"id": "d5", "openers": [{"device_id": "local", "terminal_id": "t1"}]}]}}},
                 "feedback": {"comments": [{"id": "c2", "recipient": {"device_id": "local"}, "shot": {"node": "local", "name": "shot.png"}}], "waiting": [{"to": {"device_id": "local"}}]}},
                {"device_id": "mini", "path": "/srv/p"},
            ]}),
        );
        write(
            LABELS,
            json!({"version": 1, "targets": {"local": {"w1:p1": {"owner": "v1:a"}}},
                   "devices": {"device:mini": {"w1:p1": {"owner": "v1:b"}}}}),
        );
        write(
            COMPOSER_MARKS,
            json!({"schema_version": 1, "marks": [{"pane_id": "w1:p1", "device_id": NODE,
                   "session": "s1", "since_unix_ms": 1}]}),
        );
        write(
            HOOK_FACTS,
            json!({"schema_version": 1, "panes": {"w1:p1": {"sessions": [], "seen_agent": true}}}),
        );
        write(
            INPUT_QUEUE,
            json!({"schema_version": 1, "next_id": 1, "panes": {"w1:p1": {"kind": "claude",
                   "paused": false, "lines": [{"id": 1, "text": "next", "stage_id": "s", "at_ms": 1}]}}}),
        );
        // A ledger the core loads, so its first start imports it into its
        // store: records of a released ledger's shape, given a value at every
        // key `KEYS` names.
        let released: Value = serde_json::from_str(include_str!(
            "../tests/fixtures/release-state/v1.2.10/delivery-ledger.json"
        ))
        .unwrap();
        let template = |list: &str, at: usize| released[list][at].clone();
        let digest = crate::engine::tokens::session_digest("s1");
        let actor = |device: &str| {
            json!({"pane_id": "w1:p1", "name": "a", "kind": "claude", "device_id": device,
                   "session": digest})
        };
        let with = |mut record: Value, fields: Value| {
            for (key, value) in fields.as_object().unwrap() {
                record[key] = value.clone();
            }
            record
        };
        let ledger = json!({
            "version": 1, "next_id": 9,
            "letters": [
                // Delivered to a device's agent, as a letter on its clock is.
                with(template("letters", 2), json!({"id": "letter-2", "intent": "to-mini",
                    "sender": actor("local"), "recipient": actor("mini")})),
                with(template("letters", 0), json!({"id": "letter-3", "intent": "watch-1",
                    "kind": "watch", "sender": actor("local"), "recipient": actor("local"),
                    "watch_warning": {"target": actor("local"), "activity_at_unix_ms": 1, "ordinal": 1}})),
            ],
            "watches": [with(template("watches", 0), json!({"id": "watch-4",
                "parent": actor("local"), "target": actor("local")}))],
            "agents": [with(template("agents", 0), json!({"id": "agent-1", "name": "a",
                "machine": "local", "native_machine": "local", "actor": actor("local"),
                "pane": "w1:p1", "terminal_id": "w1:p1", "host_scope": "/tmp/herdr.sock",
                "project": root, "session": "s1", "instance": "term_1"}))],
            "spawns": [with(template("spawns", 1), json!({"id": "spawn-5", "parent": "agent-1",
                "mode": "handoff", "repo": root, "path": root, "requested_path": root,
                "pane": "w1:p2", "machine": "mini", "child": null, "completed": false,
                "auto_watch_id": null, "task": {"kind": "memory_promote", "target": "m1"},
                "plan": {"plan": "1000", "step": "a", "attempt": 1,
                         "parent_session": {"device_id": NODE, "agent": "claude", "session_id": "s"}}}))],
            "identity_waits": [{"id": "wait-8", "machine": "local", "pane": "w1:p3", "name": "fork-w1-p1-1-1", "kind": "codex",
                                "owed": {"for": "fork", "origin": "agent-1"}}],
        });
        crate::delivery::ledger::from_bytes(&serde_json::to_vec(&ledger).unwrap())
            .expect("the legacy ledger is one the core loads");
        // The core wrote its ledger private.
        std::io::Write::write_all(
            &mut hide_platform::fs::private::create_new_file(&state.join(DELIVERY_LEDGER)).unwrap(),
            &serde_json::to_vec(&ledger).unwrap(),
        )
        .unwrap();
        write(
            "github-snapshot.json",
            json!({"projects": [{"root_path": root}]}),
        );
        write(
            "local-issues.json",
            json!({"version": 1, "projects": {root.clone(): []}, "devices": {"mini": {"/srv/p": []}}}),
        );
        // A mission book is written only by a build with node ids.
        write(
            MISSIONS,
            json!({"schema_version": 1, "next": 2, "missions": [{
                "id": "mission-1", "device_id": NODE, "workspace_id": "workspace:a", "project": root,
                "conductor": {
                    "actor": {"pane_id": "w1:p1", "name": "conductor", "kind": "claude", "device_id": NODE},
                    "session": {"device_id": NODE, "agent": "claude", "session_id": "s"},
                },
                "nodes": [{"key": "a", "remote_folder": ["mini", "/srv/p"],
                           "more": [{"repo": "lib", "remote_folder": ["mini", "/srv/lib"]}]}],
                "handover": {"token": "0123456789abcdef", "at_unix_ms": 1, "from": {
                    "pane_id": "w1:p1", "name": "conductor", "kind": "claude", "device_id": NODE,
                }},
            }]}),
        );

        let memory = hide_memory::MemoryStore::open(&state.join(PROJECT_MEMORY)).unwrap();
        memory
            .ensure_project(&old_project, &project, LEGACY)
            .unwrap();
        drop(memory);
        let connection = rusqlite::Connection::open(state.join(PROJECT_MEMORY)).unwrap();
        connection
            .execute(
                "INSERT INTO receipt_cursors VALUES(?1,'claude','s1',0,x'',NULL,1,0)",
                [&old_project],
            )
            .unwrap();
        drop(connection);

        // The session search file an earlier build wrote: only its Copied
        // history days are still read.
        let connection = rusqlite::Connection::open(state.join(SESSION_SEARCH)).unwrap();
        connection
            .execute_batch("CREATE TABLE policy(project TEXT PRIMARY KEY, days INTEGER NOT NULL);")
            .unwrap();
        connection
            .execute("INSERT INTO policy VALUES(?1, 30)", [&old_project])
            .unwrap();
        let (links, _) = crate::links::store::LinkStore::open(&state.join(LINKS)).unwrap();
        drop(links);
        let connection = rusqlite::Connection::open(state.join(LINKS)).unwrap();
        connection
            .execute_batch(&format!(
                "INSERT INTO projects VALUES('{old}','local','{root}','id:R',NULL,1);
                 INSERT INTO projects VALUES('project:mini','mini','/srv/p',NULL,NULL,1);
                 INSERT INTO prs VALUES('id:R',7,'{old}','b','t','u',1,NULL,NULL,1);
                 INSERT INTO pr_issues VALUES('id:R',7,'local:{root}#4','hide',1,NULL);
                 INSERT INTO worktrees VALUES('{old}','{root}','b',1,1);
                 INSERT INTO sessions(device,agent,id,path,cwd) VALUES('local','claude','s1','/f','{root}');
                 INSERT INTO sessions(device,agent,id) VALUES('mini','claude','s1');
                 INSERT INTO session_branches(device,agent,id,file,branch,first_at,last_at)
                     VALUES('local','claude','s1','/f','b',1,1);
                 INSERT INTO session_prs(device,agent,id,file,repo_name,number,at)
                     VALUES('local','claude','s1','/f','acme/p',7,1);
                 INSERT INTO session_parents VALUES('local','claude','s2','claude','s1','p','local');
                 INSERT INTO cursors(device,path,agent,stamp) VALUES('local','/f','claude','1');
                 INSERT INTO meta VALUES('listed_at','1');",
                old = old_project,
            ))
            .unwrap();
        drop(connection);
        Legacy {
            _dir: dir,
            state,
            project,
            old_project,
        }
    }

    fn read(path: &Path) -> Value {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    /// The JSON store `file` of `state` as a conversion left it: the
    /// delivery ledger's from its store.
    fn converted(state: &Path, file: &str) -> Value {
        read_store(&store_path(state, file)).unwrap().unwrap()
    }

    /// Every value a pointer pattern reaches; `*` is each array element or
    /// object value, `{key}` each object key, a number an array's element.
    pub(super) fn reach(value: &Value, pattern: &str) -> Vec<Value> {
        let mut found = vec![value.clone()];
        for part in pattern.trim_start_matches('/').split('/') {
            found = found
                .iter()
                .flat_map(|value| match part {
                    "*" => match value {
                        Value::Array(items) => items.clone(),
                        Value::Object(map) => map.values().cloned().collect(),
                        _ => Vec::new(),
                    },
                    "{key}" => value
                        .as_object()
                        .map(|map| map.keys().cloned().map(Value::String).collect())
                        .unwrap_or_default(),
                    key => match (value, key.parse::<usize>()) {
                        (Value::Array(items), Ok(at)) => {
                            items.get(at).cloned().into_iter().collect()
                        }
                        _ => value.get(key).cloned().into_iter().collect(),
                    },
                })
                .collect();
        }
        found
    }

    fn snapshot(state: &Path) -> BTreeMap<String, Vec<u8>> {
        std::fs::read_dir(state)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_file())
            .map(|entry| {
                (
                    entry.file_name().to_string_lossy().into_owned(),
                    std::fs::read(entry.path()).unwrap(),
                )
            })
            .collect()
    }

    #[test]
    fn every_machine_bound_key_is_either_rewritten_to_the_node_or_owned_through_node_json() {
        let legacy = legacy();
        let old_ledger = std::fs::read(legacy.state.join(DELIVERY_LEDGER)).unwrap();
        let before: BTreeMap<String, Value> = KEYS
            .iter()
            .filter(|(file, ..)| file.ends_with(".json"))
            .map(|(file, ..)| (file.to_string(), read(&legacy.state.join(file))))
            .collect();
        // The fixture holds a value at every key the table names, so a key
        // the table adds without a fixture value fails here.
        for (file, pattern, _, _) in KEYS.iter().filter(|(file, ..)| file.ends_with(".json")) {
            assert!(
                !reach(&before[*file], pattern).is_empty(),
                "the legacy fixture has no value at {file}{pattern}"
            );
        }

        let outcome = convert(&legacy.state, &node()).unwrap();
        assert!(outcome.files.len() >= 6, "{outcome:?}");

        for (file, pattern, mechanism, _) in
            KEYS.iter().filter(|(file, ..)| file.ends_with(".json"))
        {
            let after = reach(&converted(&legacy.state, file), pattern);
            match mechanism {
                Mechanism::Rewritten => {
                    assert!(
                        !after.contains(&json!("local")),
                        "{file}{pattern} still names `local`: {after:?}"
                    );
                }
                Mechanism::Owned => assert_eq!(
                    after,
                    reach(&before[*file], pattern),
                    "{file}{pattern} is node-owned and must not change"
                ),
            }
        }
        // No converted store names the legacy machine anywhere.
        for file in [CORE_STATE, WORKSPACE_VIEWS, LABELS, DELIVERY_LEDGER] {
            let text = converted(&legacy.state, file).to_string();
            assert!(!text.contains("\"local\""), "{file}: {text}");
        }
        // The ledger was converted in its store; its old file is as the
        // build before node ids left it, for that build to read (D-20).
        assert_eq!(
            std::fs::read(legacy.state.join(DELIVERY_LEDGER)).unwrap(),
            old_ledger
        );
        let core_state = read(&legacy.state.join(CORE_STATE));
        assert_eq!(core_state["workspace_registrations"][1]["device_id"], NODE);
        assert_eq!(
            core_state["workspace_registrations"][2]["device_id"],
            "mini"
        );
        assert_eq!(core_state["device_expanded_paths"][NODE], json!(["/x"]));
        let new_project = hide_project::project_id(NODE, &legacy.project);
        assert_eq!(
            read(&legacy.state.join(LABELS))["targets"][NODE]["w1:p1"]["owner"],
            "v1:a"
        );
        let ledger = converted(&legacy.state, DELIVERY_LEDGER);
        assert_eq!(ledger["letters"][0]["recipient"]["device_id"], "mini");
        assert_eq!(ledger["agents"][0]["machine"], NODE);
        assert_eq!(ledger["agents"][0]["actor"]["device_id"], NODE);
        assert_eq!(ledger["identity_waits"][0]["machine"], NODE);

        let memory = hide_memory::MemoryStore::open(&legacy.state.join(PROJECT_MEMORY)).unwrap();
        assert!(!memory.has_device(LEGACY).unwrap());
        assert!(memory.has_device(NODE).unwrap());
        drop(memory);
        let connection = rusqlite::Connection::open(legacy.state.join(PROJECT_MEMORY)).unwrap();
        let cursor: String = connection
            .query_row("SELECT project_id FROM receipt_cursors", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(cursor, new_project);
        // The session search file is only read (D-20); its retention row
        // reaches the project under its new id through the link record.
        let search = rusqlite::Connection::open(legacy.state.join(SESSION_SEARCH)).unwrap();
        let policy: String = search
            .query_row("SELECT project FROM policy", [], |row| row.get(0))
            .unwrap();
        assert_eq!(policy, legacy.old_project);
        drop(search);
        let (store, _) = crate::links::store::LinkStore::open(&legacy.state.join(LINKS)).unwrap();
        let policies = store.policies(&legacy.state.join(SESSION_SEARCH)).unwrap();
        assert_eq!(policies.get(&new_project), Some(&30));
        drop(store);
        assert_ne!(legacy.old_project, new_project);

        let links = rusqlite::Connection::open(legacy.state.join(LINKS)).unwrap();
        let count = |sql: &str| -> i64 { links.query_row(sql, [], |row| row.get(0)).unwrap() };
        for table in [
            "projects",
            "sessions",
            "session_branches",
            "session_prs",
            "session_parents",
            "cursors",
        ] {
            assert_eq!(
                count(&format!(
                    "SELECT COUNT(*) FROM {table} WHERE device='local'"
                )),
                0,
                "{table} still names `local`"
            );
        }
        assert_eq!(
            count("SELECT COUNT(*) FROM session_parents WHERE parent_device='local'"),
            0
        );
        assert_eq!(
            count(
                "SELECT COUNT(*) FROM session_parents WHERE parent_device='8f1c2d3e-4a5b-4c6d-8e7f-90a1b2c3d4e5'"
            ),
            1
        );
        let moved: (String, String, String, String) = links
            .query_row(
                "SELECT (SELECT device FROM projects WHERE key=?1), \
                 (SELECT project FROM prs WHERE number=7), \
                 (SELECT project FROM worktrees), (SELECT device FROM cursors)",
                [&new_project],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(
            moved,
            (
                NODE.into(),
                new_project.clone(),
                new_project.clone(),
                NODE.into()
            )
        );
        // A remote device's rows and the node-owned keys stay as they were.
        assert_eq!(
            count("SELECT COUNT(*) FROM projects WHERE device='mini' AND key='project:mini'"),
            1
        );
        assert_eq!(
            count("SELECT COUNT(*) FROM sessions WHERE device='mini'"),
            1
        );
        assert_eq!(
            count("SELECT COUNT(*) FROM pr_issues WHERE issue LIKE 'local:%#4'"),
            1
        );
        assert_eq!(count("SELECT COUNT(*) FROM meta WHERE key='listed_at'"), 1);

        assert_eq!(read(&legacy.state.join(MARKER_FILE))["node"], NODE);
    }

    /// The fields of the core state that hold no machine id, no engine id and
    /// no digest of one: the operator's own appearance and layout choices,
    /// whichever machine runs the core.
    const CORE_STATE_NAMES_NO_MACHINE: &[&str] = &[
        "schema_version",
        "left_sidebar_visible",
        "device_rail_visible",
        "right_panel_visible",
        "right_panel_section",
        "sidebar_lens",
        "task_view",
        "task_pr_only",
        "sidebar_sections",
        "practice",
        "practice_invite_closed",
        "focus_from_engine",
        "shortcut_bindings",
        "shortcut_bindings_imported",
        "browser_shortcut_bindings",
        "machine_label",
        "accent_hex",
        "theme",
        "agent_logo_mode",
        "pane_turn_row_mode",
        "color_theme",
        "link_open",
        "interface_language",
        "product_analytics_enabled",
        "rail_counts_shown",
        "product_active_days",
        "usage",
        "agent_onboarding",
        "agent_onboarding_agents",
        "first_run",
        "first_run_choices",
        "desktop_notifications",
        "screen_intros_seen",
        "sidebar_width",
        "font_size",
        "terminal_font_size",
        "terminal_font_family",
        "editor_text_scale",
        "agent_sleep_hours",
        "issue_settings",
        "conductor_settings",
        "agent_start",
        "agent_usage_limit_ignored",
    ];

    /// A core state gains a field often, and a field that names a machine
    /// (a device id, an engine pane or tab, a digest of either) must follow
    /// its machine's new id or the change stops (`devices`). A field the
    /// core saves is therefore either a row of `KEYS` or listed above with
    /// the fact that it names no machine, so a new one cannot reach a change
    /// unclassified.
    #[test]
    fn every_field_the_core_saves_is_a_row_of_the_table_or_names_no_machine() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(CORE_STATE);
        // A field left out while empty is saved here with a value, so it is
        // held to the table too.
        let state = crate::model::UiStateSnapshot {
            moving_cards: vec![crate::model::MovingCards {
                pane: Some("w1:p1".into()),
                cards: vec![crate::model::DetailItem::PullRequest {
                    workspace_id: "workspace:a".into(),
                    number: 7,
                }],
                shown: true,
            }],
            agent_usage_limit_ignored: ["claude-code".to_owned()].into(),
            ..Default::default()
        };
        crate::persistence::save(&path, &state, &Default::default()).unwrap();
        let saved = read(&path);
        let rows: Vec<&str> = KEYS
            .iter()
            .filter(|(file, ..)| *file == CORE_STATE)
            .map(|(_, pattern, ..)| pattern.trim_start_matches('/').split('/').next().unwrap())
            .collect();
        for field in saved.as_object().unwrap().keys() {
            let covered = rows.contains(&field.as_str());
            let unbound = CORE_STATE_NAMES_NO_MACHINE.contains(&field.as_str());
            assert!(
                covered != unbound,
                "{CORE_STATE} saves `{field}`, which must be a row of KEYS or listed in \
                 CORE_STATE_NAMES_NO_MACHINE, and only one of them"
            );
        }
        for field in CORE_STATE_NAMES_NO_MACHINE {
            // A field the core leaves out until it has a value is not in a
            // default save; every other listed field is.
            assert!(
                saved.get(field).is_some()
                    || matches!(*field, "focus_from_engine" | "machine_label"),
                "{field} is listed as machine-free but the core no longer saves it"
            );
        }
    }

    #[test]
    fn every_file_a_state_folder_holds_is_listed_with_how_its_machine_keys_are_kept() {
        let legacy = legacy();
        convert(&legacy.state, &node()).unwrap();
        // A file `KEYS` names is listed with the file that holds it: the
        // delivery ledger's store.
        let listed: Vec<String> = KEYS
            .iter()
            .flat_map(|(file, ..)| {
                [
                    (*file).to_owned(),
                    store_path(Path::new(""), file).display().to_string(),
                ]
            })
            .chain(UNBOUND.iter().map(|file| (*file).to_owned()))
            .collect();
        for entry in std::fs::read_dir(&legacy.state).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            assert!(
                listed.contains(&name),
                "{name} is in the state folder but neither KEYS nor UNBOUND names it"
            );
        }
        for file in UNBOUND {
            assert!(!KEYS.iter().any(|(listed, ..)| listed == file), "{file}");
        }
    }

    #[test]
    fn the_originals_are_kept_and_a_second_start_writes_nothing() {
        let legacy = legacy();
        let before = snapshot(&legacy.state);
        convert(&legacy.state, &node()).unwrap();
        let backups: Vec<PathBuf> = std::fs::read_dir(legacy.state.join(BACKUP_DIR))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(backups.len(), 1);
        for file in [CORE_STATE, WORKSPACE_VIEWS, LABELS] {
            assert_eq!(
                std::fs::read(backups[0].join(file)).unwrap(),
                before[file],
                "{file}"
            );
        }
        // The ledger's original is its old file, which stays where it was;
        // the backup keeps the store as the import made it, before its keys
        // were rewritten.
        assert_eq!(
            std::fs::read(legacy.state.join(DELIVERY_LEDGER)).unwrap(),
            before[DELIVERY_LEDGER]
        );
        assert!(!backups[0].join(DELIVERY_LEDGER).exists());
        let kept = crate::delivery::store::load(&backups[0].join(DELIVERY_STORE)).unwrap();
        assert_eq!(
            kept,
            crate::delivery::store::as_upgraded(
                crate::delivery::ledger::from_bytes(&before[DELIVERY_LEDGER]).unwrap(),
                &kept
            )
        );
        assert!(backups[0].join(PROJECT_MEMORY).is_file());
        let copy = rusqlite::Connection::open(backups[0].join(LINKS)).unwrap();
        let legacy_rows: i64 = copy
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE device='local'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            legacy_rows, 1,
            "the links copy holds the rows before the move"
        );

        let converted = snapshot(&legacy.state);
        let again = convert(&legacy.state, &node()).unwrap();
        assert_eq!(again, Outcome::default());
        let after = snapshot(&legacy.state);
        assert_eq!(
            after.keys().collect::<Vec<_>>(),
            converted.keys().collect::<Vec<_>>()
        );
        for (file, bytes) in &after {
            assert!(bytes == &converted[file], "{file} was written again");
        }
    }

    fn backup_folders(state: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(state.join(BACKUP_DIR))
            .map(|entries| {
                entries
                    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    /// A start whose link record has nothing to change, though the old
    /// session search file still names the Projects, copies no
    /// `links.sqlite3` and makes no backup folder (with-hide/hide#3154).
    #[test]
    fn starts_that_change_no_link_row_copy_no_link_record() {
        let legacy = legacy();
        convert(&legacy.state, &node()).unwrap();
        let first = backup_folders(&legacy.state);
        assert_eq!(first.len(), 1);
        assert!(legacy.state.join(SESSION_SEARCH).is_file());
        for start in 0..2 {
            assert_eq!(convert(&legacy.state, &node()).unwrap(), Outcome::default());
            assert_eq!(backup_folders(&legacy.state), first, "start {start}");
        }
    }

    fn make_backup_folders(root: &Path, names: &[&str]) {
        for name in names {
            std::fs::create_dir_all(root.join(name)).unwrap();
            std::fs::write(root.join(name).join(CORE_STATE), b"{}").unwrap();
        }
    }

    fn keep(backup: &Backup) -> String {
        backup
            .copy_with(CORE_STATE, |destination| {
                std::fs::write(destination, b"{}").map_err(|error| error.to_string())
            })
            .unwrap();
        backup
            .directory
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    }

    fn sorted(mut names: Vec<String>) -> Vec<String> {
        names.sort();
        names
    }

    /// A start's first look removes the oldest finished folders first, of
    /// either kind, though it makes no folder (a start a later step refuses
    /// still trims); the plan's folder and the newest conversion folder stay
    /// however old, a folder Hide did not name is neither counted nor
    /// removed, and a look with nothing over the cap removes nothing.
    #[test]
    fn backups_past_the_cap_go_oldest_first_and_a_plan_keeps_its_own() {
        let legacy = legacy();
        let root = legacy.state.join(BACKUP_DIR);
        make_backup_folders(
            &root,
            &[
                "100",
                "device-ids-150",
                "200",
                "300",
                "device-ids-400",
                "500",
                "before-upgrade-150",
                "kept-by-hand",
            ],
        );
        // A plan an earlier start left names the oldest renaming folder.
        let plan = json!({
            "version": 1, "backup": "device-ids-150", "renames": {}, "named": [],
            "registrations": {}, "projects": [],
        });
        std::fs::write(
            legacy.state.join(devices::JOURNAL),
            serde_json::to_vec(&plan).unwrap(),
        )
        .unwrap();

        let (_, records) = crate::diagnostics::capture(|| Backup::new(&legacy.state, false));
        let removed: Vec<&str> = records
            .iter()
            .filter(|record| record["kind"] == "node_migration.backup_removed")
            .filter_map(|record| record["folder"].as_str())
            .collect();
        assert_eq!(removed, ["100", "200", "300"], "oldest first, each logged");
        let looked = backup_folders(&legacy.state);
        assert_eq!(
            looked,
            [
                "500",
                "before-upgrade-150",
                "device-ids-150",
                "device-ids-400",
                "kept-by-hand"
            ]
        );
        Backup::new(&legacy.state, false);
        assert_eq!(backup_folders(&legacy.state), looked);
    }

    /// A backup folder that cannot be listed is logged and nothing is
    /// removed; the start goes on.
    #[test]
    fn a_backup_folder_that_cannot_be_listed_is_logged_and_left() {
        let legacy = legacy();
        std::fs::write(legacy.state.join(BACKUP_DIR), b"not a folder").unwrap();
        let (_, records) = crate::diagnostics::capture(|| Backup::new(&legacy.state, false));
        assert!(
            records
                .iter()
                .any(|record| record["kind"] == "node_migration.backup_trim_failed"),
            "{records:?}"
        );
        assert!(legacy.state.join(BACKUP_DIR).is_file());
    }

    /// A start that converts and renames makes two folders and leaves no
    /// more than the cap, both of its own among them.
    #[test]
    fn a_start_that_converts_and_renames_keeps_the_cap() {
        let legacy = legacy();
        let root = legacy.state.join(BACKUP_DIR);
        make_backup_folders(&root, &["100", "200", "300"]);
        let conversion = keep(&Backup::new(&legacy.state, false));
        let renaming = keep(&Backup {
            directory: root.join(format!("{RENAMING_BACKUP}{}", u64::MAX)),
        });
        assert_eq!(
            backup_folders(&legacy.state),
            sorted(vec!["300".into(), conversion, renaming])
        );
    }

    /// A conversion resumed into an older folder keeps it while the start's
    /// renaming makes room, though a newer finished folder exists.
    #[test]
    fn a_renaming_keeps_the_resumed_conversion_folder() {
        let legacy = legacy();
        let root = legacy.state.join(BACKUP_DIR);
        make_backup_folders(&root, &["100", "200", "300", "device-ids-350"]);
        let conversion = keep(&Backup::new(&legacy.state, true));
        assert_eq!(conversion, "300", "the conversion resumes its folder");
        let renaming = keep(&Backup {
            directory: root.join(format!("{RENAMING_BACKUP}{}", u64::MAX)),
        });
        assert_eq!(
            backup_folders(&legacy.state),
            sorted(vec![conversion, "device-ids-350".into(), renaming])
        );
    }

    #[test]
    fn a_store_that_cannot_be_converted_stops_the_start_names_the_file_and_keeps_the_rest() {
        let legacy = legacy();
        // The node's own copy of the Project already exists: moving the
        // legacy one onto it would merge two Projects, so nothing moves.
        let memory = hide_memory::MemoryStore::open(&legacy.state.join(PROJECT_MEMORY)).unwrap();
        memory
            .ensure_project(
                &hide_project::project_id(NODE, &legacy.project),
                &legacy.project,
                NODE,
            )
            .unwrap();
        drop(memory);
        let before = snapshot(&legacy.state);

        let refusal = convert(&legacy.state, &node()).unwrap_err();
        assert_eq!(refusal.file, legacy.state.join(PROJECT_MEMORY));
        assert!(
            refusal.to_string().contains("project-memory.sqlite3"),
            "{refusal}"
        );
        let after = snapshot(&legacy.state);
        for file in [
            CORE_STATE,
            WORKSPACE_VIEWS,
            LABELS,
            DELIVERY_LEDGER,
            SESSION_SEARCH,
            LINKS,
        ] {
            assert_eq!(after[file], before[file], "{file} changed");
        }
        assert!(!legacy.state.join(MARKER_FILE).exists());
        let memory = hide_memory::MemoryStore::open(&legacy.state.join(PROJECT_MEMORY)).unwrap();
        assert!(
            memory.has_device(LEGACY).unwrap(),
            "the transaction rolled back"
        );
    }

    #[test]
    fn a_conversion_leaves_the_search_file_byte_for_byte_and_its_retention_follows_each_project() {
        let legacy = legacy();
        // A Project Memory knows but no folder registers.
        let beta = legacy.project.with_file_name("beta");
        std::fs::create_dir_all(&beta).unwrap();
        let old_beta = hide_project::project_id(LEGACY, &beta);
        let memory = hide_memory::MemoryStore::open(&legacy.state.join(PROJECT_MEMORY)).unwrap();
        memory.ensure_project(&old_beta, &beta, LEGACY).unwrap();
        drop(memory);
        let search_path = legacy.state.join(SESSION_SEARCH);
        let search = rusqlite::Connection::open(&search_path).unwrap();
        search
            .execute("INSERT INTO policy VALUES(?1, 7)", [&old_beta])
            .unwrap();
        drop(search);
        let before = std::fs::read(&search_path).unwrap();

        convert(&legacy.state, &node()).unwrap();
        assert_eq!(
            std::fs::read(&search_path).unwrap(),
            before,
            "never written"
        );
        let (store, _) = crate::links::store::LinkStore::open(&legacy.state.join(LINKS)).unwrap();
        let policies = store.policies(&search_path).unwrap();
        assert_eq!(
            policies.get(&hide_project::project_id(NODE, &beta)),
            Some(&7)
        );
        assert_eq!(
            policies.get(&hide_project::project_id(NODE, &legacy.project)),
            Some(&30)
        );
    }

    #[test]
    fn a_converted_folder_starts_while_another_writer_holds_the_search_index() {
        let legacy = legacy();
        convert(&legacy.state, &node()).unwrap();
        let writer = rusqlite::Connection::open(legacy.state.join(SESSION_SEARCH)).unwrap();
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert_eq!(convert(&legacy.state, &node()).unwrap(), Outcome::default());
        writer.execute_batch("ROLLBACK").unwrap();
    }

    #[test]
    fn a_link_row_the_move_would_land_on_stops_the_start_and_rolls_the_record_back() {
        let legacy = legacy();
        let links = rusqlite::Connection::open(legacy.state.join(LINKS)).unwrap();
        links
            .execute(
                "INSERT INTO sessions(device,agent,id) VALUES(?1,'claude','s1')",
                [NODE],
            )
            .unwrap();
        drop(links);
        let refusal = convert(&legacy.state, &node()).unwrap_err();
        assert_eq!(refusal.file, legacy.state.join(LINKS));
        assert!(refusal.reason.contains("sessions"), "{refusal}");
        let links = rusqlite::Connection::open(legacy.state.join(LINKS)).unwrap();
        let legacy_rows: i64 = links
            .query_row(
                "SELECT COUNT(*) FROM projects WHERE device='local'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(legacy_rows, 1, "the transaction rolled back");
        assert!(!legacy.state.join(MARKER_FILE).exists());
        drop(links);

        // Retried, it fails the same way and adds no copies.
        convert(&legacy.state, &node()).unwrap_err();
        let backups: Vec<PathBuf> = std::fs::read_dir(legacy.state.join(BACKUP_DIR))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(backups.len(), 1, "{backups:?}");
        let mut kept: Vec<String> = std::fs::read_dir(&backups[0])
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        kept.sort();
        assert!(kept.contains(&LINKS.to_owned()), "{kept:?}");
        assert!(
            kept.iter().all(|name| !name.ends_with(".partial")),
            "{kept:?}"
        );
        let copy = rusqlite::Connection::open(backups[0].join(LINKS)).unwrap();
        let original_rows: i64 = copy
            .query_row(
                "SELECT COUNT(*) FROM projects WHERE device='local'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(original_rows, 1, "the kept copy is the original");
    }

    #[test]
    fn a_folder_owned_by_another_node_is_refused_untouched() {
        let legacy = legacy();
        std::fs::write(
            legacy.state.join(MARKER_FILE),
            serde_json::to_vec(&json!({"version": 1, "node": "other-node"})).unwrap(),
        )
        .unwrap();
        let before = snapshot(&legacy.state);
        let refusal = convert(&legacy.state, &node()).unwrap_err();
        assert_eq!(refusal.file, legacy.state.join(MARKER_FILE));
        assert!(refusal.reason.contains("other-node"), "{refusal}");
        assert_eq!(snapshot(&legacy.state), before);
    }

    #[test]
    fn a_store_of_a_version_this_build_does_not_read_is_left_to_its_loader() {
        let dir = tempfile::tempdir().unwrap();
        let unknown = br#"{"schema_version": 99, "workspaces": [{"device_id": "local"}]}"#;
        std::fs::write(dir.path().join(WORKSPACE_VIEWS), unknown).unwrap();
        let outcome = convert(dir.path(), &node()).unwrap();
        assert!(outcome.files.is_empty(), "{outcome:?}");
        assert_eq!(
            std::fs::read(dir.path().join(WORKSPACE_VIEWS)).unwrap(),
            unknown
        );
        assert!(!dir.path().join(BACKUP_DIR).exists());
    }

    #[test]
    fn a_folder_both_names_wrote_keeps_the_entries_of_both() {
        let dir = tempfile::tempdir().unwrap();
        let core_state = json!({
            "schema_version": 1,
            "device_expanded_paths": {"local": ["/a", "/b"], NODE: ["/b", "/c"]},
            "expanded_inactive_project_device_ids": ["local", NODE, "mini"],
        });
        std::fs::write(dir.path().join(CORE_STATE), core_state.to_string()).unwrap();
        convert(dir.path(), &node()).unwrap();
        assert_eq!(
            read(&dir.path().join(CORE_STATE))["device_expanded_paths"],
            json!({NODE: ["/b", "/c", "/a"]})
        );
        assert_eq!(
            read(&dir.path().join(CORE_STATE))["expanded_inactive_project_device_ids"],
            json!([NODE, "mini"])
        );
    }

    #[test]
    fn a_ledger_the_longer_id_would_push_past_its_loader_limit_stops_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let actor = json!({"device_id": "local", "pane_id": "p"});
        let letter = json!({"sender": actor, "recipient": actor});
        // Each letter grows by twice the id's extra length once converted.
        let letter_bytes = letter.to_string().len() + 1;
        let growth = 2 * (NODE.len() - LEGACY.len());
        let count = crate::delivery::FILE_LIMIT / (letter_bytes + growth) + 1;
        let ledger = json!({"version": 1, "letters": vec![letter.clone(); count]});
        let bytes = serde_json::to_vec(&ledger).unwrap();
        assert!(
            bytes.len() <= crate::delivery::FILE_LIMIT,
            "fixture starts loadable"
        );
        std::fs::write(dir.path().join(DELIVERY_LEDGER), &bytes).unwrap();
        // A store converted before the ledger in a start that went through.
        let core_state = json!({"schema_version": 1, "focused_device_id": "local"}).to_string();
        std::fs::write(dir.path().join(CORE_STATE), &core_state).unwrap();
        let before = snapshot(dir.path());

        let refusal = convert(dir.path(), &node()).unwrap_err();
        assert_eq!(refusal.file, dir.path().join(DELIVERY_LEDGER));
        assert!(
            refusal.to_string().contains("move the file aside"),
            "{refusal}"
        );
        assert_eq!(snapshot(dir.path()), before, "nothing was written");
        assert!(!dir.path().join(BACKUP_DIR).exists());
    }

    #[test]
    fn a_ledger_its_loader_already_refuses_is_left_to_that_loader() {
        let dir = tempfile::tempdir().unwrap();
        let actor = json!({"device_id": "local", "pane_id": "p"});
        let letter = json!({"sender": actor, "recipient": actor});
        let count = crate::delivery::FILE_LIMIT / letter.to_string().len() + 1;
        let bytes =
            serde_json::to_vec(&json!({"version": 1, "letters": vec![letter; count]})).unwrap();
        assert!(
            bytes.len() > crate::delivery::FILE_LIMIT,
            "fixture starts unloadable"
        );
        std::fs::write(dir.path().join(DELIVERY_LEDGER), &bytes).unwrap();

        let outcome = convert(dir.path(), &node()).unwrap();
        assert!(outcome.files.is_empty(), "{outcome:?}");
        assert_eq!(
            std::fs::read(dir.path().join(DELIVERY_LEDGER)).unwrap(),
            bytes
        );
        assert_eq!(
            read(&dir.path().join(MARKER_FILE)),
            json!({"version": 1, "node": NODE})
        );
    }

    #[test]
    fn an_empty_folder_gets_only_its_owner() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = convert(dir.path(), &node()).unwrap();
        assert_eq!(outcome, Outcome::default());
        assert_eq!(
            read(&dir.path().join(MARKER_FILE)),
            json!({"version": 1, "node": NODE})
        );
    }
}

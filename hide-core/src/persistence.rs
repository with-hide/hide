use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Mutex;

use hide_platform::fs::identity::{self, FileId};

use serde::{Deserialize, Serialize};

use crate::model::{
    AgentLogoMode, ColorTheme, DeviceRegistration, LinkOpen, OverviewGraphChoices,
    PRACTICE_CHAPTER_LIMIT, PRACTICE_STEP_LIMIT, PaneCompletion, PaneReadRecord, PaneTurnRowMode,
    PracticeProgress, RightPanelSection, SidebarLens, SidebarProject, SidebarSections, TaskView,
    ThemePreference, UiStateSnapshot, WorkspaceRegistration, default_accent_hex, default_font_size,
    default_pane_text_scale, default_panel_visible, default_sidebar_width,
    default_terminal_font_size, practice_chapter_id_valid,
};

const UI_STATE_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, Deserialize, Serialize)]
struct StoredUiState {
    #[serde(default)]
    resolved_sessions: BTreeMap<String, crate::agent_state::sessions::Resolution>,
    #[serde(default)]
    revisit_sessions: BTreeMap<String, crate::agent_state::sessions::RevisitMark>,
    #[serde(default)]
    pinned_sessions: BTreeMap<String, u64>,
    #[serde(default)]
    stray_dismissals: BTreeMap<String, crate::agent_state::tally::project_status::StrayDismissal>,
    #[serde(default)]
    session_resolution_inputs: BTreeMap<String, u64>,
    #[serde(default)]
    session_collapsed_checkout_ids: Vec<String>,
    #[serde(default)]
    session_open_folds: Vec<String>,
    schema_version: u32,
    #[serde(default = "default_panel_visible")]
    left_sidebar_visible: bool,
    #[serde(default = "default_panel_visible")]
    device_rail_visible: bool,
    #[serde(default = "default_panel_visible")]
    right_panel_visible: bool,
    #[serde(default)]
    right_panel_section: RightPanelSection,
    expanded_paths: Vec<String>,
    #[serde(default)]
    device_expanded_paths: BTreeMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    add_project_folder: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    device_add_project_folders: BTreeMap<String, String>,
    #[serde(default)]
    collapsed_workspace_ids: Vec<String>,
    #[serde(default)]
    collapsed_checkout_ids: Vec<String>,
    /// The web Projects list's opened checkouts; absent in an older store,
    /// which loads with every checkout closed.
    #[serde(default)]
    expanded_checkout_ids: Vec<String>,
    /// Project paths whose Inactive checkout row is open. The project path is
    /// stable across navigator rebuilds and matches the existing path-keyed
    /// expansion contract.
    #[serde(default)]
    expanded_inactive_checkout_project_paths: Vec<String>,
    /// Device ids whose Inactive projects row is open.
    #[serde(default)]
    expanded_inactive_project_device_ids: Vec<String>,
    /// Folded heads of another machine's work, by machine and folder.
    #[serde(default)]
    folded_guest_work: Vec<crate::guest_panes::GuestWorkFold>,
    #[serde(default)]
    project_base_branches: BTreeMap<String, String>,
    #[serde(default)]
    project_settings: BTreeMap<String, crate::project_settings::ProjectSettings>,
    /// The folded-by-default agent tree's open rows. The former
    /// `collapsed_agent_pane_ids` key is ignored on load and dropped on the
    /// next write: the ids it held name panes of the earlier Herdr server,
    /// and a first launch after the upgrade starts every parent folded
    /// (PRD D-11).
    #[serde(default)]
    expanded_agent_pane_ids: Vec<String>,
    #[serde(default)]
    sessions_expanded_agent_pane_ids: Vec<String>,
    /// Kept as text, like `theme`: absent in a store written before the
    /// 태스크 list existed, which loads on the projects (PRD sidebar-task-lens
    /// D-25), and a value this build does not know loads the same way.
    #[serde(default)]
    sidebar_lens: Option<String>,
    #[serde(default)]
    task_view: Option<String>,
    /// Kept as JSON so a value this build cannot read loads as every project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sidebar_project: Option<serde_json::Value>,
    #[serde(default)]
    task_pr_only: bool,
    /// Kept as JSON and read via [`SidebarSections::read_stored`], so a section
    /// name this build does not know or an invalid entry is dropped and the
    /// rest of the store still loads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sidebar_sections: Option<serde_json::Value>,
    /// Kept as JSON and read chapter by chapter (`read_practice`), so a
    /// chapter this build cannot read is dropped and the rest still load.
    #[serde(default)]
    practice: Option<serde_json::Value>,
    #[serde(default)]
    practice_invite_closed: bool,
    /// An older build's 보기 slots, read once to move their cards onto
    /// trays (PRD lane-desk-pair-view D-18) and never written again: the
    /// slot in front (`detail`, for the pane `detail_pane`) and the slots of
    /// the panes not in front (`detail_panes`). Kept as JSON and read item
    /// by item, so a card this build cannot read is left out and the rest
    /// still move.
    #[serde(default, skip_serializing)]
    detail: Option<serde_json::Value>,
    #[serde(default, skip_serializing)]
    detail_pane: Option<String>,
    #[serde(default, skip_serializing)]
    detail_panes: Option<serde_json::Value>,
    /// The cards still moving onto their pane's tray, while any are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    moving_cards: Option<serde_json::Value>,
    /// Kept as JSON and read record by record
    /// (`OverviewGraphChoices::read_stored`), so a record this build cannot
    /// read is left out and the rest of the store still loads.
    #[serde(default)]
    overview_graph: Option<serde_json::Value>,
    selected_path: Option<String>,
    selected_pane_id: Option<String>,
    /// Written only by a core move's rekey and left out once taken, so an
    /// ordinary store never carries it and an older build ignores it.
    #[serde(
        rename = "focus_from_engine",
        alias = "focus_from_herdr",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    focus_from_engine: bool,
    #[serde(default)]
    shortcut_bindings: BTreeMap<String, String>,
    /// Absent in a store written before the shortcut import existed, which loads
    /// as not imported and so imports once.
    #[serde(default)]
    shortcut_bindings_imported: bool,
    #[serde(default)]
    browser_shortcut_bindings: BTreeMap<String, String>,
    #[serde(default)]
    focused_device_id: Option<String>,
    #[serde(default)]
    focused_checkout_id: Option<String>,
    #[serde(default)]
    workspace_registrations: Vec<StoredRegistration>,
    /// Read one by one, so a registration this build cannot place (an SSH
    /// alias and a node that dials in together, or neither, as only a hand
    /// edit writes) is dropped with a diagnostic instead of making the whole
    /// store unreadable.
    #[serde(default, deserialize_with = "readable_device_registrations")]
    device_registrations: Vec<DeviceRegistration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    machine_label: Option<String>,
    #[serde(default = "default_accent_hex")]
    accent_hex: String,
    /// Kept as text so a value this build does not know loads as Dark with a
    /// diagnostic instead of making the whole store unreadable. Absent in a
    /// store written before the web theme existed, which loads as Dark.
    #[serde(default)]
    theme: Option<String>,
    /// `shown` or `hidden`; a store written before the logo mode existed
    /// loads as hidden.
    #[serde(default)]
    agent_logo_mode: Option<String>,
    /// `one_line`, `two_lines` or `off`; a store written before the mode
    /// existed loads as one line.
    #[serde(default)]
    pane_turn_row_mode: Option<String>,
    /// Kept as text for the same reason as `theme`; absent in a store written
    /// before the color theme existed, which loads as Hide (D-04).
    #[serde(default)]
    color_theme: Option<String>,
    /// `hide` or `browser`, kept as text for the same reason as `theme`;
    /// absent in a store written before the choice existed, which loads as Hide.
    #[serde(default)]
    link_open: Option<String>,
    #[serde(default)]
    interface_language: Option<serde_json::Value>,
    #[serde(default)]
    usage: crate::usage::prefs::UsagePreferences,
    #[serde(default)]
    agent_onboarding: Option<crate::model::AgentOnboarding>,
    #[serde(default)]
    agent_onboarding_agents: Vec<String>,
    #[serde(default)]
    first_run: Option<crate::model::FirstRun>,
    #[serde(default)]
    first_run_choices: crate::model::FirstRunChoices,
    #[serde(default)]
    desktop_notifications: bool,
    #[serde(default = "default_panel_visible")]
    product_analytics_enabled: bool,
    #[serde(default = "default_panel_visible")]
    rail_counts_shown: bool,
    #[serde(default)]
    product_active_days: crate::product_analytics::ActiveDays,
    #[serde(default)]
    screen_intros_seen: BTreeSet<crate::model::ScreenIntro>,
    #[serde(default = "default_sidebar_width")]
    sidebar_width: u32,
    #[serde(default = "default_font_size")]
    font_size: f32,
    /// Absent in a store from before the Terminal text slider: every
    /// terminal keeps the size it drew.
    #[serde(default = "default_terminal_font_size")]
    terminal_font_size: f32,
    /// Absent in a store from before the Terminal font: every terminal keeps
    /// the `--font-mono` token.
    #[serde(default)]
    terminal_font_family: String,
    #[serde(default)]
    pane_text_scales: BTreeMap<String, f32>,
    /// Absent in a store written while the editor's zoom still lived in
    /// `pane_text_scales`, where the pane prune kept deleting it. It loads at
    /// the default scale, so the operator's editor opens unzoomed once.
    #[serde(default = "default_pane_text_scale")]
    editor_text_scale: f32,
    /// Absent in a store written before Hide owned the read axis. It loads as
    /// an empty map, which reads as everything unread, rather than bumping the
    /// schema version and discarding the rest of the operator's state.
    #[serde(default)]
    pane_read_records: BTreeMap<String, PaneReadRecord>,
    /// Absent in a store written before completions were kept; loads empty,
    /// so a completion a restored server no longer reports is lost once.
    #[serde(default)]
    pane_completions: BTreeMap<String, PaneCompletion>,
    /// Absent in a store written before Hide kept each pane's launch choice;
    /// loads empty, so an agent started before then restarts on its CLI's
    /// defaults, as it did.
    #[serde(default)]
    pane_launches: BTreeMap<String, crate::model::PaneLaunch>,
    /// Absent in a store written before a helper device could be switched,
    /// and whenever no switched device waits for its first open.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    device_switch_opens: BTreeSet<String>,
    /// Absent in a store written before the request view; loads empty, and
    /// each row's wait starts over once.
    #[serde(default)]
    request_verbs: BTreeMap<String, crate::request_view::VerbRecord>,
    /// Each pane's last reported terminal size, as (rows, cols). The engine sizes
    /// a pane's PTY from the attach, so a launch that already knows a pane's
    /// size attaches at it and takes one full frame instead of one at a guess
    /// and a second after the resize. Absent in a store written before that,
    /// which loads empty and makes the first launch after it wait one canvas
    /// build for the size, as a first launch always does.
    #[serde(default)]
    pane_terminal_sizes: BTreeMap<String, (u16, u16)>,
    /// The hours, or 0 for an Off the operator chose
    /// (`agent_sleep::stored_after_hours`). Absent in a store written before
    /// the choices became 1 to 24 hours, which moves `agent_sleep_after_hours`
    /// once (`agent_sleep::loaded_after_hours`).
    #[serde(default)]
    agent_sleep_hours: Option<u32>,
    /// The choice as builds before the 1 to 24 hours choices wrote it, read
    /// only to move it and never written: there 24 was the default as well
    /// as a choice, so a key of its own is what lets a 24 chosen since stay.
    #[serde(default, skip_serializing)]
    agent_sleep_after_hours: Option<u32>,
    /// Absent in a store written before issue sources could be chosen, which
    /// loads every project at its default source.
    #[serde(default)]
    project_issue_sources: BTreeMap<String, String>,
    #[serde(default)]
    issue_settings: StoredIssueSettings,
    /// Absent in a store written before Settings › Mission, which loads
    /// the defaults. Kept as a value, as `detail` is, so one this build
    /// cannot read or refuses loads the defaults instead of making the whole
    /// store unreadable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    conductor_settings: Option<serde_json::Value>,
    /// Settings › Agents › 권한, this machine's and each device's, kept as
    /// values: an entry this build cannot read loads as 매번 물어보기 rather
    /// than as the default full access, and the rest loads
    /// (`stored_permissions`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    agent_permissions: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device_agent_permissions: Option<serde_json::Value>,
    /// Settings › Agents › 사용 한도 무시, a list of adapter ids kept as a
    /// value: an entry this build cannot read is left out and the rest loads
    /// (`stored_ignored_limits`). Absent while no agent's is on, and in a
    /// store written before it existed; a `null` is a value, not an absence.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    agent_usage_limit_ignored: Option<serde_json::Value>,
    /// The agent kind and per-kind model last started with. Absent in a
    /// store written before it existed, which seeds it once from the removed
    /// `issue_settings.default_agent` (PRD home-device-rail D-18).
    #[serde(default)]
    agent_start: Option<crate::model::AgentStartChoice>,
    /// The stamps and the sleeping agents; absent loads as none.
    #[serde(default)]
    agent_sleep: crate::agent_sleep::AgentSleepStore,
    /// The archived sessions; absent loads as none.
    #[serde(default)]
    session_archive: crate::session_archive::SessionArchive,
    /// The agents' waits (PRD core-wait B26); absent loads as none, and a
    /// store no wait was ever made in is not written. Kept as JSON and read
    /// wait by wait (`WaitStore::read_stored`), so a wait on a target a later
    /// build added is left out and the rest of the store still loads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    waits: Option<serde_json::Value>,
    /// Absent in a store written before the recent list existed, which loads
    /// empty. More entries than the limit (a hand edit) are cut to it.
    #[serde(default)]
    recent_checkouts: Vec<crate::model::RecentCheckout>,
    /// Absent in a store written before the recent place order existed,
    /// which loads its `recent_pane_ids` instead. More entries than the
    /// limit (a hand edit) are cut to it.
    #[serde(default)]
    recent_places: Vec<crate::model::RecentPlace>,
    /// The panes the keyboard had been in, as a build before places saved
    /// them: read once into `recent_places` when that is absent, and never
    /// written again.
    #[serde(default, skip_serializing)]
    recent_pane_ids: Vec<String>,
    /// Absent in a store written before Rename was recorded, which loads
    /// empty: no tab named before then counts as the operator's until it is
    /// renamed again. More entries than the limit (a hand edit) are cut to it.
    #[serde(default)]
    operator_tab_names: BTreeMap<String, String>,
    /// Absent unless the retirement of an old Home (`~/hide`) is pending.
    #[serde(default)]
    home_retire: Vec<crate::model::HomeRetirement>,
}

/// A registration as stored. `home` is only ever read: the release before
/// the retirement of Home (PRD retire-hide-home) flagged a device's Home
/// registration with it, and `decode` records one pending retirement for it
/// and leaves the registration exactly as stored (B8, B13); the next save
/// drops the flag.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct StoredRegistration {
    #[serde(flatten)]
    registration: WorkspaceRegistration,
    #[serde(default, skip_serializing)]
    home: bool,
}

/// The registrations as an ordinary list, and one pending retirement per
/// registration the older store flagged as its device's Home. The registration
/// stays as it was (name and pin) until its helper answers what `~/hide`
/// holds, so nothing is decided before the folder has been looked at; it is
/// an ordinary pinned project meanwhile (D-04, D-08).
fn read_registrations(
    stored: Vec<StoredRegistration>,
) -> (
    Vec<WorkspaceRegistration>,
    Vec<crate::model::HomeRetirement>,
) {
    let mut retirements = Vec::new();
    let registrations = stored
        .into_iter()
        .map(|stored| {
            if stored.home {
                retirements.push(crate::model::HomeRetirement {
                    device_id: stored.registration.device_id.clone(),
                    registration_id: stored.registration.id.clone(),
                });
            }
            stored.registration
        })
        .collect();
    (registrations, retirements)
}

/// Settings › Issues as stored. `default_agent` is only ever read: it named
/// the Start dialog's first agent until every start surface shared one
/// remembered choice, and it seeds that choice once; the next save drops it.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct StoredIssueSettings {
    #[serde(flatten)]
    settings: crate::model::IssueSettingsSnapshot,
    #[serde(default, skip_serializing)]
    default_agent: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LoadDisposition {
    Loaded,
    /// Loaded, but a stored appearance value was not one this build knows;
    /// each named field took its default.
    Unrecognized(Vec<UnrecognizedField>),
    Missing,
    /// The file was there and could not be used: why and where the original
    /// is, and whether it was set aside, rather than left in its place.
    Unread {
        message: String,
        set_aside: bool,
    },
}

/// The cards of an older build's 보기 slots, and of an earlier move this
/// build has not finished, each with the pane whose tray takes it (PRD
/// lane-desk-pair-view D-18). A card that does not read is left out and says
/// so; the rest move.
fn moving_cards(
    front: Option<serde_json::Value>,
    front_pane: Option<String>,
    kept: Option<serde_json::Value>,
    moving: Option<serde_json::Value>,
    unrecognized: &mut Vec<UnrecognizedField>,
) -> Vec<crate::model::MovingCards> {
    let mut unread = false;
    let slot = |pane: Option<String>, value: &serde_json::Value, unread: &mut bool| {
        let cards = value
            .get("items")
            .and_then(serde_json::Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        let card = serde_json::from_value(item.clone()).ok();
                        *unread |= card.is_none();
                        card
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let shown = value
            .get("shown")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        (!cards.is_empty()).then_some(crate::model::MovingCards { pane, cards, shown })
    };
    let mut out = Vec::new();
    if let Some(front) = &front {
        out.extend(slot(front_pane, front, &mut unread));
    }
    if let Some(serde_json::Value::Array(slots)) = &kept {
        for held in slots {
            let pane = held
                .get("pane")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            match (pane, held.get("slot")) {
                (Some(pane), Some(value)) => out.extend(slot(Some(pane), value, &mut unread)),
                _ => unread = true,
            }
        }
    }
    if let Some(moving) = moving {
        match serde_json::from_value::<Vec<crate::model::MovingCards>>(moving) {
            Ok(moving) => out.extend(moving.into_iter().filter(|held| !held.cards.is_empty())),
            Err(_) => unread = true,
        }
    }
    if unread {
        unrecognized.push(UnrecognizedField::Detail);
    }
    // What an older build's slots held at most: 20 cards each, the front
    // slot and 64 kept ones. A file past that was not written by Hide; the
    // move keeps the newest cards within it.
    const SLOT_CARDS: usize = 20;
    const SLOTS: usize = 65;
    out.truncate(SLOTS);
    for held in &mut out {
        let older = held.cards.len().saturating_sub(SLOT_CARDS);
        held.cards.drain(..older);
    }
    out
}

/// A stored appearance field whose value this build does not know.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnrecognizedField {
    /// The mode; Dark was used.
    Theme,
    /// The color theme; Hide was used.
    ColorTheme,
    /// Where a web link opens; Hide was used.
    LinkOpen,
    /// The agent logo mode; hidden was used.
    AgentLogoMode,
    /// The pane turn row mode; one line was used.
    PaneTurnRowMode,
    /// The sidebar's lens or the 태스크 view option; the projects, grouped
    /// by state, was used.
    SidebarLens,
    /// The project the sidebar's lists are narrowed to; every project was used.
    SidebarProject,
    /// The sidebar sections' order, fold or hidden state; recognized entries loaded.
    SidebarSections,
    /// Practice-mode progress; the chapters that read loaded.
    Practice,
    /// A card of an older build's 보기 slot; the cards that read move.
    Detail,
    /// Records of the Overview map's choices; the ones that read loaded.
    OverviewGraph,
    /// An agent's wait, such as one on a target a later build added; the
    /// waits that read loaded.
    Waits,
    /// Settings › Mission; the defaults were used.
    ConductorSettings,
    /// An agent's 권한 in Settings › Agents; 매번 물어보기 was used for it.
    AgentPermissions,
    /// An agent's 사용 한도 무시 in Settings › Agents; its limit holds, and
    /// the entries that read loaded.
    AgentUsageLimitIgnored,
}

/// A stored value as it is, `null` included, so only an absent field is
/// `None`.
fn present<'de, D: serde::Deserializer<'de>>(
    value: D,
) -> Result<Option<serde_json::Value>, D::Error> {
    serde_json::Value::deserialize(value).map(Some)
}

/// The agents whose usage limit the stored `value` ignores. Only the id the
/// core writes for an agent whose weekly usage Hide reads is one; anything
/// else is left out, so that agent is held to its limit, and `unread` says so.
fn stored_ignored_limits(value: Option<serde_json::Value>, unread: &mut bool) -> BTreeSet<String> {
    let entries = match value {
        None => return BTreeSet::new(),
        Some(serde_json::Value::Array(entries)) => entries,
        Some(_) => {
            *unread = true;
            return BTreeSet::new();
        }
    };
    entries
        .into_iter()
        .filter_map(|entry| {
            let kept = entry.as_str().filter(|id| {
                crate::runtime::agent_usage_limit::weekly_usage_agent(id)
                    .is_some_and(|row| row.id == *id)
            });
            if kept.is_none() {
                *unread = true;
            }
            kept.map(str::to_owned)
        })
        .collect()
}

/// One machine's stored 권한 by agent. An entry this build cannot read is
/// 매번 물어보기, never the default full access, and so is every agent when
/// the whole value cannot be read: a choice the operator made to be asked is
/// not widened by a file it cannot read; `unread` says so.
fn stored_permissions(
    value: Option<serde_json::Value>,
    unread: &mut bool,
) -> crate::agent_permission::AgentPermissions {
    match value {
        None => BTreeMap::new(),
        Some(serde_json::Value::Object(agents)) => agents
            .into_iter()
            .map(|(agent, value)| {
                let permission = serde_json::from_value(value).unwrap_or_else(|_| {
                    *unread = true;
                    crate::agent_permission::AgentPermission::Ask
                });
                (agent, permission)
            })
            .collect(),
        Some(_) => {
            *unread = true;
            crate::agent_permission::every_agent_asks()
        }
    }
}

/// What the removed native app's state file holds for `shortcut_bindings`.
#[derive(Debug, PartialEq)]
pub enum NativeAppShortcuts {
    /// No file: that app never saved state under this account.
    Missing,
    Found(BTreeMap<String, String>),
    /// The file is there but its bindings could not be read.
    Unreadable,
}

/// A state file larger than this is not read: the import is one field of a
/// file another app wrote, never a reason to load an unbounded one.
const NATIVE_APP_STATE_READ_CAP: u64 = 8 * 1024 * 1024;

#[derive(Deserialize)]
struct NativeAppShortcutFields {
    #[serde(default)]
    shortcut_bindings: BTreeMap<String, String>,
}

/// Reads only `shortcut_bindings` from the removed native app's state file;
/// the rest of that file was that app's, and the core takes nothing else from it.
pub fn read_native_app_shortcuts(path: &Path) -> NativeAppShortcuts {
    let bytes = match fs::metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return NativeAppShortcuts::Missing;
        }
        Err(_) => return NativeAppShortcuts::Unreadable,
        Ok(metadata) if metadata.len() > NATIVE_APP_STATE_READ_CAP => {
            return NativeAppShortcuts::Unreadable;
        }
        Ok(_) => match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return NativeAppShortcuts::Missing;
            }
            Err(_) => return NativeAppShortcuts::Unreadable,
        },
    };
    match serde_json::from_slice::<NativeAppShortcutFields>(&bytes) {
        Ok(fields) => NativeAppShortcuts::Found(fields.shortcut_bindings),
        Err(_) => NativeAppShortcuts::Unreadable,
    }
}

fn readable_device_registrations<'de, D>(
    deserializer: D,
) -> Result<Vec<DeviceRegistration>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let values = Vec::<serde_json::Value>::deserialize(deserializer)?;
    Ok(values
        .into_iter()
        .filter_map(|value| match serde_json::from_value(value) {
            Ok(registration) => Some(registration),
            Err(error) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "ui_state",
                    "kind": "device_registration.unreadable",
                    "reason": error.to_string(),
                }));
                None
            }
        })
        .collect())
}

/// Terminal sizes are kept beside the UI state rather than inside it: they
/// are PTY geometry the core attaches with, and the shell never draws them,
/// so they do not belong on the snapshot wire.
pub type PaneTerminalSizes = BTreeMap<String, (u16, u16)>;

type LoadedState = (UiStateSnapshot, PaneTerminalSizes, LoadDisposition);

fn defaults(disposition: LoadDisposition) -> LoadedState {
    (
        UiStateSnapshot::default(),
        PaneTerminalSizes::new(),
        disposition,
    )
}

/// The core state the core starts with and saves over from then on: a file
/// it cannot read is kept first (`latest_file::read_or_set_aside`), and the
/// core starts with the defaults.
pub fn load(path: &Path) -> LoadedState {
    let read = crate::latest_file::read_or_set_aside(path, u64::MAX, decode);
    match read {
        Ok(Some(stored)) => stored,
        Ok(None) => defaults(LoadDisposition::Missing),
        Err(unread) => defaults(LoadDisposition::Unread {
            message: unread.to_string(),
            set_aside: unread.kept.is_ok(),
        }),
    }
}

/// The choices the panes' agents were started with, for the engine, which
/// reads them before the core starts and leaves a file it cannot read to the
/// core's [`load`].
pub(crate) fn pane_launches(path: &Path) -> BTreeMap<String, crate::model::PaneLaunch> {
    fs::read(path)
        .ok()
        .and_then(|bytes| decode(&bytes).ok())
        .map(|(state, _, _)| state.pane_launches)
        .unwrap_or_default()
}

/// The machines `path`'s core state registers as nodes that dial this core
/// in, by id: only a core moved here before 1.2.0 holds any (PRD
/// device-connect-iroh D-46). Read with no core running, by the daemon's
/// own questions about the folder; a folder with no core state holds none,
/// and a state this build does not read is an error, never an empty answer.
pub fn dialing_nodes(path: &Path) -> Result<Vec<String>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let (state, _, _) = decode(&bytes)
        .map_err(|_| format!("{}: not a core state this build reads", path.display()))?;
    Ok(state
        .device_registrations
        .into_iter()
        .filter(|registration| registration.origin == crate::model::LinkOrigin::Inbound)
        .map(|registration| registration.id)
        .collect())
}

/// Reads the stored practice progress chapter by chapter and returns it with
/// how many entries were dropped: one that is not a chapter id with a
/// readable progress, a step past the limit, or past the chapter limit.
fn read_practice(value: serde_json::Value) -> (BTreeMap<String, PracticeProgress>, usize) {
    let serde_json::Value::Object(entries) = value else {
        return (BTreeMap::new(), 1);
    };
    let mut practice = BTreeMap::new();
    let mut dropped = 0;
    for (chapter, entry) in entries {
        let progress = serde_json::from_value::<PracticeProgress>(entry)
            .ok()
            .filter(|progress| progress.step <= PRACTICE_STEP_LIMIT);
        match progress {
            Some(progress)
                if practice_chapter_id_valid(&chapter)
                    && practice.len() < PRACTICE_CHAPTER_LIMIT =>
            {
                practice.insert(chapter, progress);
            }
            _ => dropped += 1,
        }
    }
    (practice, dropped)
}

/// The state `bytes` hold, or why they are none of this build: the place of
/// the fault alone, since the parser's own words can quote the file.
fn decode(bytes: &[u8]) -> Result<LoadedState, String> {
    let stored: StoredUiState = serde_json::from_slice(bytes).map_err(|error| {
        format!(
            "could not be decoded at line {}, column {}",
            error.line(),
            error.column()
        )
    })?;
    if stored.schema_version != UI_STATE_SCHEMA_VERSION {
        return Err(format!(
            "has schema version {}, expected {UI_STATE_SCHEMA_VERSION}",
            stored.schema_version
        ));
    }
    let mut unrecognized = Vec::new();
    let theme = match stored.theme.as_deref() {
        None => ThemePreference::Dark,
        Some(value) => ThemePreference::parse(value).unwrap_or_else(|| {
            unrecognized.push(UnrecognizedField::Theme);
            ThemePreference::Dark
        }),
    };
    let color_theme = match stored.color_theme.as_deref() {
        None => ColorTheme::Hide,
        Some(value) => ColorTheme::parse(value).unwrap_or_else(|| {
            unrecognized.push(UnrecognizedField::ColorTheme);
            ColorTheme::Hide
        }),
    };
    let link_open = match stored.link_open.as_deref() {
        None => LinkOpen::Hide,
        Some(value) => LinkOpen::parse(value).unwrap_or_else(|| {
            unrecognized.push(UnrecognizedField::LinkOpen);
            LinkOpen::Hide
        }),
    };
    let agent_logo_mode = match stored.agent_logo_mode.as_deref() {
        None => AgentLogoMode::Hidden,
        Some(value) => AgentLogoMode::parse(value).unwrap_or_else(|| {
            unrecognized.push(UnrecognizedField::AgentLogoMode);
            AgentLogoMode::Hidden
        }),
    };
    let pane_turn_row_mode = match stored.pane_turn_row_mode.as_deref() {
        None => PaneTurnRowMode::OneLine,
        Some(value) => PaneTurnRowMode::parse(value).unwrap_or_else(|| {
            unrecognized.push(UnrecognizedField::PaneTurnRowMode);
            PaneTurnRowMode::OneLine
        }),
    };
    let sidebar_lens = match stored.sidebar_lens.as_deref() {
        None => SidebarLens::default(),
        Some(value) => SidebarLens::parse_stored(value).unwrap_or_else(|| {
            unrecognized.push(UnrecognizedField::SidebarLens);
            SidebarLens::default()
        }),
    };
    let task_view = match stored.task_view.as_deref() {
        None => TaskView::default(),
        Some(value) => TaskView::parse(value).unwrap_or_else(|| {
            unrecognized.push(UnrecognizedField::SidebarLens);
            TaskView::default()
        }),
    };
    let sidebar_project = stored.sidebar_project.and_then(|value| {
        serde_json::from_value::<SidebarProject>(value)
            .map_err(|_| unrecognized.push(UnrecognizedField::SidebarProject))
            .ok()
    });
    let practice = match stored.practice {
        None => BTreeMap::new(),
        Some(value) => {
            let (practice, dropped) = read_practice(value);
            if dropped > 0 {
                unrecognized.push(UnrecognizedField::Practice);
            }
            practice
        }
    };
    let moving_cards = moving_cards(
        stored.detail,
        stored.detail_pane,
        stored.detail_panes,
        stored.moving_cards,
        &mut unrecognized,
    );
    let sidebar_sections = match stored.sidebar_sections {
        None => SidebarSections::default(),
        Some(value) => match SidebarSections::read_stored(value) {
            Ok((sections, false)) => sections,
            Ok((sections, true)) => {
                unrecognized.push(UnrecognizedField::SidebarSections);
                sections
            }
            Err(()) => {
                unrecognized.push(UnrecognizedField::SidebarSections);
                SidebarSections::default()
            }
        },
    };
    let overview_graph = match stored.overview_graph {
        None => OverviewGraphChoices::default(),
        Some(value) => match OverviewGraphChoices::read_stored(value) {
            Ok((choices, 0)) => choices,
            Ok((choices, _)) => {
                unrecognized.push(UnrecognizedField::OverviewGraph);
                choices
            }
            Err(_) => {
                unrecognized.push(UnrecognizedField::OverviewGraph);
                OverviewGraphChoices::default()
            }
        },
    };
    let waits = match stored.waits {
        None => crate::waits::WaitStore::default(),
        Some(value) => match crate::waits::WaitStore::read_stored(value) {
            Ok((waits, 0)) => waits,
            Ok((waits, _)) => {
                unrecognized.push(UnrecognizedField::Waits);
                waits
            }
            Err(_) => {
                unrecognized.push(UnrecognizedField::Waits);
                crate::waits::WaitStore::default()
            }
        },
    };
    let mut permissions_unread = false;
    let agent_permissions = stored_permissions(stored.agent_permissions, &mut permissions_unread);
    let device_agent_permissions: BTreeMap<String, crate::agent_permission::AgentPermissions> =
        match stored.device_agent_permissions {
            None => BTreeMap::new(),
            Some(serde_json::Value::Object(devices)) => devices
                .into_iter()
                .map(|(device, value)| {
                    (
                        device,
                        stored_permissions(Some(value), &mut permissions_unread),
                    )
                })
                .collect(),
            // Which devices it named is lost with it: every device this
            // state registers asks for every agent.
            Some(_) => {
                permissions_unread = true;
                stored
                    .device_registrations
                    .iter()
                    .map(|device| {
                        (
                            device.id.clone(),
                            crate::agent_permission::every_agent_asks(),
                        )
                    })
                    .collect()
            }
        };
    if permissions_unread {
        unrecognized.push(UnrecognizedField::AgentPermissions);
    }
    let mut limits_unread = false;
    let agent_usage_limit_ignored =
        stored_ignored_limits(stored.agent_usage_limit_ignored, &mut limits_unread);
    if limits_unread {
        unrecognized.push(UnrecognizedField::AgentUsageLimitIgnored);
    }
    let conductor_settings = match stored.conductor_settings {
        None => crate::missions::ConductorSettings::default(),
        Some(value) => crate::missions::ConductorSettings::from_stored(value)
            .ok()
            .filter(|settings| settings.validate().is_ok())
            .unwrap_or_else(|| {
                unrecognized.push(UnrecognizedField::ConductorSettings);
                crate::missions::ConductorSettings::default()
            }),
    };
    let (workspace_registrations, flagged) = read_registrations(stored.workspace_registrations);
    let mut home_retire = stored.home_retire;
    for retirement in flagged {
        if !home_retire.contains(&retirement) {
            home_retire.push(retirement);
        }
    }
    let disposition = if unrecognized.is_empty() {
        LoadDisposition::Loaded
    } else {
        LoadDisposition::Unrecognized(unrecognized)
    };
    Ok((
        UiStateSnapshot {
            resolved_sessions: stored.resolved_sessions,
            revisit_sessions: stored.revisit_sessions,
            pinned_sessions: stored.pinned_sessions,
            stray_dismissals: stored.stray_dismissals,
            session_resolution_inputs: stored.session_resolution_inputs,
            session_collapsed_checkout_ids: stored.session_collapsed_checkout_ids,
            session_open_folds: stored.session_open_folds,
            left_sidebar_visible: stored.left_sidebar_visible,
            device_rail_visible: stored.device_rail_visible,
            right_panel_visible: stored.right_panel_visible,
            right_panel_section: stored.right_panel_section,
            explorer_shown: false,
            expanded_paths: stored.expanded_paths,
            device_expanded_paths: stored.device_expanded_paths,
            add_project_folder: stored.add_project_folder,
            device_add_project_folders: stored.device_add_project_folders,
            collapsed_workspace_ids: stored.collapsed_workspace_ids,
            collapsed_checkout_ids: stored.collapsed_checkout_ids,
            expanded_checkout_ids: stored.expanded_checkout_ids,
            expanded_inactive_checkout_project_paths: stored
                .expanded_inactive_checkout_project_paths,
            expanded_inactive_project_device_ids: stored.expanded_inactive_project_device_ids,
            folded_guest_work: stored.folded_guest_work,
            project_base_branches: stored.project_base_branches,
            project_settings: stored.project_settings,
            project_settings_writes: BTreeMap::new(),
            expanded_agent_pane_ids: stored.expanded_agent_pane_ids,
            sessions_expanded_agent_pane_ids: stored.sessions_expanded_agent_pane_ids,
            sidebar_lens,
            task_view,
            sidebar_project,
            task_pr_only: stored.task_pr_only,
            sidebar_sections,
            practice,
            practice_invite_closed: stored.practice_invite_closed,
            moving_cards,
            overview_graph,
            selected_path: stored.selected_path,
            selected_pane_id: stored.selected_pane_id,
            focus_from_engine: stored.focus_from_engine,
            shortcut_bindings: stored.shortcut_bindings,
            shortcut_bindings_imported: stored.shortcut_bindings_imported,
            browser_shortcut_bindings: stored.browser_shortcut_bindings,
            focused_device_id: stored.focused_device_id,
            focused_checkout_id: stored.focused_checkout_id,
            workspace_registrations,
            home_retire,
            device_registrations: stored.device_registrations,
            machine_label: stored.machine_label,
            accent_hex: stored.accent_hex,
            theme,
            agent_logo_mode,
            pane_turn_row_mode,
            color_theme,
            link_open,
            interface_language: stored.interface_language,
            usage: stored.usage.restored(),
            agent_onboarding: stored.agent_onboarding,
            agent_onboarding_agents: stored.agent_onboarding_agents,
            first_run: stored.first_run,
            first_run_choices: stored.first_run_choices,
            desktop_notifications: stored.desktop_notifications,
            product_analytics_enabled: stored.product_analytics_enabled,
            rail_counts_shown: stored.rail_counts_shown,
            product_active_days: stored.product_active_days,
            screen_intros_seen: stored.screen_intros_seen,
            sidebar_width: stored.sidebar_width,
            font_size: stored.font_size,
            terminal_font_size: stored.terminal_font_size,
            terminal_font_family: stored.terminal_font_family,
            pane_text_scales: stored.pane_text_scales,
            editor_text_scale: stored.editor_text_scale,
            conversation_pane_ids: Default::default(),
            pane_read_records: stored.pane_read_records,
            pane_completions: stored.pane_completions,
            pane_launches: stored.pane_launches,
            device_switch_opens: stored.device_switch_opens,
            request_verbs: stored.request_verbs,
            agent_sleep_after_hours: crate::agent_sleep::loaded_after_hours(
                stored.agent_sleep_hours,
                stored.agent_sleep_after_hours,
            ),
            project_issue_sources: stored
                .project_issue_sources
                .into_iter()
                .filter(|(_, source)| {
                    source == crate::tasks::GITHUB || source == crate::tasks::LOCAL
                })
                .collect(),
            agent_start: stored.agent_start.unwrap_or_else(|| {
                crate::model::AgentStartChoice::seeded(
                    stored.issue_settings.default_agent.as_deref(),
                )
            }),
            issue_settings: stored.issue_settings.settings,
            conductor_settings,
            agent_permissions,
            device_agent_permissions,
            agent_usage_limit_ignored,
            agent_sleep: {
                let mut store = stored.agent_sleep;
                store.after_load();
                store
            },
            session_archive: {
                let mut archive = stored.session_archive;
                archive.after_load();
                archive
            },
            waits,
            recent_checkouts: {
                let mut recent = stored.recent_checkouts;
                recent.truncate(crate::model::RECENT_CHECKOUT_LIMIT);
                recent
            },
            recent_places: {
                let mut recent = if stored.recent_places.is_empty() {
                    stored
                        .recent_pane_ids
                        .into_iter()
                        .map(|pane_id| crate::model::RecentPlace::Pane { pane_id })
                        .collect()
                } else {
                    stored.recent_places
                };
                recent.truncate(crate::model::RECENT_PLACE_LIMIT);
                recent
            },
            operator_tab_names: stored
                .operator_tab_names
                .into_iter()
                .take(crate::model::OPERATOR_TAB_NAME_LIMIT)
                .collect(),
        },
        stored.pane_terminal_sizes,
        disposition,
    ))
}

/// The folders whose chain of folders from the volume's root this process has
/// made durable, by the folder's file identity. That chain is a fact about
/// the folder, not about one save, so a save reaches it again only for a
/// folder it has not seen, a replaced one included; every save still flushes
/// its file and the file's folder.
static DURABLE_FOLDERS: Mutex<Vec<FileId>> = Mutex::new(Vec::new());

/// More folders than a process keeps its UI state in; past it the oldest is
/// forgotten and made durable again on its next save.
const DURABLE_FOLDER_LIMIT: usize = 8;

fn establish_folder_once(folder: &Path) -> std::io::Result<()> {
    let id = identity::file_id(folder)?;
    let known = |folders: &Vec<FileId>| folders.contains(&id);
    if known(&DURABLE_FOLDERS.lock().unwrap_or_else(|e| e.into_inner())) {
        return Ok(());
    }
    let canonical = hide_platform::fs::private::establish_dir_durability(folder)
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    #[cfg(test)]
    tests::CHAINS_ESTABLISHED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(id);
    // A folder replaced while its chain was made durable is not the one
    // recorded, and its next save makes its own chain durable.
    if identity::file_id(&canonical)? == id {
        let mut folders = DURABLE_FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
        if !known(&folders) {
            if folders.len() == DURABLE_FOLDER_LIMIT {
                folders.remove(0);
            }
            folders.push(id);
        }
    }
    Ok(())
}

pub fn save(
    path: &Path,
    state: &UiStateSnapshot,
    pane_terminal_sizes: &PaneTerminalSizes,
) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| "UI state path has no parent directory".to_owned())?;
    // Existence alone cannot authorize a destructive close. Reuse the
    // platform's checked ancestor barriers, outside the runtime lock.
    // An untrusted directory refuses the receipt.
    if !state.agent_sleep.dormant.is_empty() || !state.session_archive.is_empty() {
        establish_folder_once(parent).map_err(|_| {
            "UI state directory persistence could not be confirmed; no new close or start was sent"
                .to_owned()
        })?;
    }
    hide_platform::fs::private::create_dir_all(parent)
        .map_err(|_| "UI state directory could not be prepared".to_owned())?;
    let stored = StoredUiState {
        resolved_sessions: state.resolved_sessions.clone(),
        revisit_sessions: state.revisit_sessions.clone(),
        pinned_sessions: state.pinned_sessions.clone(),
        stray_dismissals: state.stray_dismissals.clone(),
        session_resolution_inputs: state.session_resolution_inputs.clone(),
        session_collapsed_checkout_ids: state.session_collapsed_checkout_ids.clone(),
        session_open_folds: state.session_open_folds.clone(),
        schema_version: UI_STATE_SCHEMA_VERSION,
        left_sidebar_visible: state.left_sidebar_visible,
        device_rail_visible: state.device_rail_visible,
        right_panel_visible: state.right_panel_visible,
        right_panel_section: state.right_panel_section,
        expanded_paths: state.expanded_paths.clone(),
        device_expanded_paths: state.device_expanded_paths.clone(),
        add_project_folder: state.add_project_folder.clone(),
        device_add_project_folders: state.device_add_project_folders.clone(),
        collapsed_workspace_ids: state.collapsed_workspace_ids.clone(),
        collapsed_checkout_ids: state.collapsed_checkout_ids.clone(),
        expanded_checkout_ids: state.expanded_checkout_ids.clone(),
        expanded_inactive_checkout_project_paths: state
            .expanded_inactive_checkout_project_paths
            .clone(),
        expanded_inactive_project_device_ids: state.expanded_inactive_project_device_ids.clone(),
        folded_guest_work: state.folded_guest_work.clone(),
        project_base_branches: state.project_base_branches.clone(),
        project_settings: state.project_settings.clone(),
        expanded_agent_pane_ids: state.expanded_agent_pane_ids.clone(),
        sessions_expanded_agent_pane_ids: state.sessions_expanded_agent_pane_ids.clone(),
        sidebar_lens: Some(state.sidebar_lens.as_str().to_owned()),
        task_view: Some(state.task_view.as_str().to_owned()),
        sidebar_project: state.sidebar_project.as_ref().map(|project| {
            serde_json::to_value(project).expect("the sidebar's project serializes")
        }),
        task_pr_only: state.task_pr_only,
        sidebar_sections: Some(
            serde_json::to_value(&state.sidebar_sections)
                .expect("the sidebar's section layout serializes"),
        ),
        practice: Some(
            serde_json::to_value(&state.practice).expect("practice progress serializes"),
        ),
        practice_invite_closed: state.practice_invite_closed,
        detail: None,
        detail_pane: None,
        detail_panes: None,
        moving_cards: (!state.moving_cards.is_empty()).then(|| {
            serde_json::to_value(&state.moving_cards).expect("the moving cards serialize")
        }),
        overview_graph: Some(
            serde_json::to_value(&state.overview_graph)
                .expect("the Overview map's choices serialize"),
        ),
        selected_path: state.selected_path.clone(),
        selected_pane_id: state.selected_pane_id.clone(),
        focus_from_engine: state.focus_from_engine,
        shortcut_bindings: state.shortcut_bindings.clone(),
        shortcut_bindings_imported: state.shortcut_bindings_imported,
        browser_shortcut_bindings: state.browser_shortcut_bindings.clone(),
        focused_device_id: state.focused_device_id.clone(),
        focused_checkout_id: state.focused_checkout_id.clone(),
        workspace_registrations: state
            .workspace_registrations
            .iter()
            .cloned()
            .map(|registration| StoredRegistration {
                registration,
                home: false,
            })
            .collect(),
        home_retire: state.home_retire.clone(),
        device_registrations: state.device_registrations.clone(),
        machine_label: state.machine_label.clone(),
        accent_hex: state.accent_hex.clone(),
        theme: Some(state.theme.as_str().to_owned()),
        agent_logo_mode: Some(state.agent_logo_mode.as_str().to_owned()),
        pane_turn_row_mode: Some(state.pane_turn_row_mode.as_str().to_owned()),
        color_theme: Some(state.color_theme.as_str().to_owned()),
        link_open: Some(state.link_open.as_str().to_owned()),
        interface_language: state.interface_language.clone(),
        usage: state.usage.clone(),
        agent_onboarding: state.agent_onboarding,
        agent_onboarding_agents: state.agent_onboarding_agents.clone(),
        first_run: state.first_run,
        first_run_choices: state.first_run_choices.clone(),
        desktop_notifications: state.desktop_notifications,
        product_analytics_enabled: state.product_analytics_enabled,
        rail_counts_shown: state.rail_counts_shown,
        product_active_days: state.product_active_days,
        screen_intros_seen: state.screen_intros_seen.clone(),
        sidebar_width: state.sidebar_width,
        font_size: state.font_size,
        terminal_font_size: state.terminal_font_size,
        terminal_font_family: state.terminal_font_family.clone(),
        pane_text_scales: state.pane_text_scales.clone(),
        editor_text_scale: state.editor_text_scale,
        pane_read_records: state.pane_read_records.clone(),
        pane_completions: state.pane_completions.clone(),
        pane_launches: state.pane_launches.clone(),
        device_switch_opens: state.device_switch_opens.clone(),
        request_verbs: state.request_verbs.clone(),
        pane_terminal_sizes: pane_terminal_sizes.clone(),
        agent_sleep_hours: Some(crate::agent_sleep::stored_after_hours(
            state.agent_sleep_after_hours,
        )),
        agent_sleep_after_hours: None,
        project_issue_sources: state.project_issue_sources.clone(),
        issue_settings: StoredIssueSettings {
            settings: state.issue_settings.clone(),
            default_agent: None,
        },
        conductor_settings: Some(
            serde_json::to_value(&state.conductor_settings).expect("Settings › Mission serializes"),
        ),
        agent_start: Some(state.agent_start.clone()),
        agent_permissions: (!state.agent_permissions.is_empty()).then(|| {
            serde_json::to_value(&state.agent_permissions).expect("agent permissions serialize")
        }),
        device_agent_permissions: (!state.device_agent_permissions.is_empty()).then(|| {
            serde_json::to_value(&state.device_agent_permissions)
                .expect("agent permissions serialize")
        }),
        agent_usage_limit_ignored: (!state.agent_usage_limit_ignored.is_empty()).then(|| {
            serde_json::to_value(&state.agent_usage_limit_ignored)
                .expect("ignored usage limits serialize")
        }),
        agent_sleep: state.agent_sleep.clone(),
        session_archive: state.session_archive.clone(),
        waits: (!state.waits.is_empty())
            .then(|| serde_json::to_value(&state.waits).expect("waits serialize")),
        recent_checkouts: state.recent_checkouts.clone(),
        recent_places: state.recent_places.clone(),
        recent_pane_ids: Vec::new(),
        operator_tab_names: state.operator_tab_names.clone(),
    };
    let bytes = serde_json::to_vec_pretty(&stored)
        .map_err(|_| "UI state could not be encoded".to_owned())?;
    crate::latest_file::may_save(path).map_err(|why| format!("{} {why}", path.display()))?;
    hide_platform::fs::atomic::write_file_durable(
        path,
        &bytes,
        hide_platform::fs::atomic::DurableAccess::Private,
    )
    .map(|_| ())
    .map_err(|error| {
        crate::diagnostic!(serde_json::json!({
            "component": "ui_state",
            "kind": "ui_state.durable_save_failed",
            "phase": error.phase(),
        }));
        "UI state persistence could not be confirmed".to_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(bytes: &[u8]) -> LoadedState {
        super::decode(bytes).expect("a core state of this build")
    }

    /// Each folder whose whole chain a save made durable, once per time.
    pub(super) static CHAINS_ESTABLISHED: Mutex<Vec<FileId>> = Mutex::new(Vec::new());

    fn chains_established(folder: &Path) -> usize {
        let id = identity::file_id(folder).unwrap();
        CHAINS_ESTABLISHED
            .lock()
            .unwrap()
            .iter()
            .filter(|established| **established == id)
            .count()
    }

    #[test]
    fn a_save_makes_its_folders_chain_durable_once_until_the_folder_is_replaced() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("state");
        hide_platform::fs::private::create_dir(&folder).unwrap();
        let path = folder.join("ui-state.json");
        let mut state = UiStateSnapshot::default();
        state.agent_sleep.dormant.insert(
            crate::agent_sleep::SleepId::new().unwrap(),
            crate::agent_sleep::fixture_record("w1:p1"),
        );

        save(&path, &state, &BTreeMap::new()).unwrap();
        save(&path, &state, &BTreeMap::new()).unwrap();
        assert_eq!(chains_established(&folder), 1);

        let earlier = root.path().join("earlier");
        fs::rename(&folder, &earlier).unwrap();
        hide_platform::fs::private::create_dir(&folder).unwrap();
        save(&path, &state, &BTreeMap::new()).unwrap();
        save(&path, &state, &BTreeMap::new()).unwrap();

        assert_eq!(chains_established(&folder), 1);
        assert_eq!(chains_established(&earlier), 1);
        assert_eq!(load(&path).0.agent_sleep.dormant.len(), 1);
    }

    /// An archived session saves through the state folder's barrier and
    /// loads back, on every system (PRD session-archive B33, D-24).
    #[test]
    fn an_archived_session_saves_through_the_folders_barrier_and_loads_back() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("state");
        hide_platform::fs::private::create_dir(&folder).unwrap();
        let path = folder.join("core-state.json");
        let mut state = UiStateSnapshot::default();
        let id = crate::session_archive::ArchiveId::new().unwrap();
        state
            .session_archive
            .admit(
                id.clone(),
                crate::session_archive::fixture_record(
                    vec![
                        crate::session_archive::fixture_member("root", None),
                        crate::session_archive::fixture_member("child", Some("root")),
                    ],
                    7,
                ),
                &|_| false,
                &|_| false,
            )
            .unwrap();

        save(&path, &state, &BTreeMap::new()).unwrap();
        assert_eq!(chains_established(&folder), 1);
        let loaded = load(&path).0.session_archive;
        assert_eq!(loaded.records.len(), 1);
        assert_eq!(loaded.records[&id].members.len(), 2);
        assert_eq!(loaded.records[&id].archived_at_unix_ms, 7);
    }

    /// with-hide/hide#3587: a session's pin and its place among the pins are
    /// read back after a relaunch, and a store from before pins loads none.
    #[test]
    fn a_session_pin_survives_saving_and_reading_the_ui_state_back() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        let state = UiStateSnapshot {
            pinned_sessions: [("w1:p2".to_owned(), 7), ("w1:p1".to_owned(), 8)].into(),
            ..UiStateSnapshot::default()
        };
        save(&path, &state, &PaneTerminalSizes::new()).expect("persist the pins");
        let (restored, _sizes, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(restored.pinned_sessions, state.pinned_sessions);

        let older =
            br#"{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null}"#;
        let (older_state, _sizes, older_disposition) = decode(older);
        assert_eq!(older_disposition, LoadDisposition::Loaded);
        assert!(older_state.pinned_sessions.is_empty());
    }

    #[test]
    fn retired_git_panel_restores_overview_without_losing_other_ui_state() {
        let mut persisted = serde_json::to_value(UiStateSnapshot::default()).unwrap();
        persisted["right_panel_section"] = serde_json::json!("git");
        persisted["expanded_agent_pane_ids"] = serde_json::json!(["parent"]);
        let state: UiStateSnapshot = serde_json::from_value(persisted).unwrap();
        assert_eq!(state.right_panel_section, RightPanelSection::Overview);
        assert_eq!(state.expanded_agent_pane_ids, ["parent"]);
        assert_eq!(
            serde_json::to_value(&state).unwrap()["right_panel_section"],
            "overview"
        );
        assert_eq!(
            RightPanelSection::parse("git"),
            Some(RightPanelSection::Overview)
        );
    }

    /// A registration keeps the shape stores were written in: a dialed
    /// device by its alias and how far it is named (none for one an earlier
    /// build added under its alias's id), a node that dials in by its flag, a WSL
    /// distribution by its name. One that names more than one or none is
    /// dropped alone and the rest of the store loads, which is also how a
    /// build from before WSL devices reads a WSL record (it knows neither
    /// field it names), so going back to it keeps every SSH device.
    #[test]
    fn device_registrations_load_by_how_their_link_opens() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        save(
            &path,
            &UiStateSnapshot::default(),
            &PaneTerminalSizes::new(),
        )
        .unwrap();
        let mut persisted: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let dialed = serde_json::json!({"id": "studio", "label": "studio", "ssh_alias": "studio-host", "host_consent": null, "naming": "named"});
        // A device added by this build, not yet connected.
        let pending = serde_json::json!({"id": "new-host", "label": "new", "ssh_alias": "new-host", "host_consent": null, "naming": "pending"});
        // One an earlier build added under its alias's id: no naming field.
        let legacy = serde_json::json!({"id": "old-host", "label": "old", "ssh_alias": "old-host", "host_consent": null});
        let inbound = serde_json::json!({"id": "laptop", "label": "MacBook", "ssh_alias": null, "host_consent": null, "inbound": true});
        let wsl = serde_json::json!({"id": "wsl-ubuntu", "label": "WSL Ubuntu", "ssh_alias": null, "host_consent": null, "wsl_distro": "Ubuntu"});
        let peer = serde_json::json!({"id": "windows-pc", "label": "Windows PC", "ssh_alias": null, "host_consent": null, "peer_key": "ab".repeat(32)});
        // What a build from before WSL devices reads of the same record.
        let wsl_as_an_older_build_reads_it = serde_json::json!({"id": "wsl-old", "label": "WSL Ubuntu", "ssh_alias": null, "host_consent": null});
        persisted["device_registrations"] = serde_json::json!([
            dialed,
            pending,
            legacy,
            inbound,
            wsl,
            peer,
            {"id": "both", "label": "both", "ssh_alias": "both-host", "inbound": true},
            {"id": "wsl-and-peer", "label": "both", "wsl_distro": "Ubuntu", "peer_key": "ab".repeat(32)},
            {"id": "short-key", "label": "short", "peer_key": "abcd"},
            {"id": "alias-and-wsl", "label": "both", "ssh_alias": "both-host", "wsl_distro": "Ubuntu"},
            {"id": "neither", "label": "neither"},
            wsl_as_an_older_build_reads_it,
        ]);
        persisted["expanded_agent_pane_ids"] = serde_json::json!(["parent"]);
        fs::write(&path, serde_json::to_vec(&persisted).unwrap()).unwrap();

        let (state, _, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(state.expanded_agent_pane_ids, ["parent"]);
        let origins: Vec<_> = state
            .device_registrations
            .iter()
            .map(|registration| (registration.id.as_str(), registration.origin.clone()))
            .collect();
        assert_eq!(
            origins,
            [
                (
                    "studio",
                    crate::model::LinkOrigin::Dialed {
                        ssh_alias: "studio-host".to_owned(),
                        naming: crate::model::DeviceNaming::Named
                    }
                ),
                (
                    "new-host",
                    crate::model::LinkOrigin::Dialed {
                        ssh_alias: "new-host".to_owned(),
                        naming: crate::model::DeviceNaming::Pending
                    }
                ),
                (
                    "old-host",
                    crate::model::LinkOrigin::Dialed {
                        ssh_alias: "old-host".to_owned(),
                        naming: crate::model::DeviceNaming::Legacy
                    }
                ),
                ("laptop", crate::model::LinkOrigin::Inbound),
                (
                    "wsl-ubuntu",
                    crate::model::LinkOrigin::Wsl {
                        distro: "Ubuntu".to_owned()
                    }
                ),
                (
                    "windows-pc",
                    crate::model::LinkOrigin::Peer {
                        key: "ab".repeat(32),
                        switched: false,
                    }
                ),
            ]
        );
        assert_eq!(
            serde_json::to_value(&state.device_registrations).unwrap(),
            serde_json::json!([dialed, pending, legacy, inbound, wsl, peer])
        );
    }

    // PRD D-11: the folded set is not migrated. An old store's collapsed
    // ids name panes of a server that has since been restarted, so they are
    // dropped and every parent starts folded.
    #[test]
    fn a_stored_collapsed_set_is_ignored_and_every_parent_starts_folded() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_path_buf();
        let path = root.join("state.json");
        save(
            &path,
            &UiStateSnapshot::default(),
            &PaneTerminalSizes::new(),
        )
        .unwrap();
        let mut persisted: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        persisted["collapsed_agent_pane_ids"] = serde_json::json!(["w1:p1", "w1:p2"]);
        fs::write(&path, serde_json::to_vec(&persisted).unwrap()).unwrap();
        let (state, _, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert!(state.expanded_agent_pane_ids.is_empty());
        save(&path, &state, &PaneTerminalSizes::new()).unwrap();
        let rewritten: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(rewritten.get("collapsed_agent_pane_ids").is_none());
        assert_eq!(rewritten["expanded_agent_pane_ids"], serde_json::json!([]));
    }

    /// Tabs are segments of a checkout's agent list, not rows that fold, so
    /// the stored fold choice is ignored on load and dropped on the next write.
    #[test]
    fn a_stored_tab_fold_choice_loads_and_is_dropped_on_the_next_write() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        save(
            &path,
            &UiStateSnapshot::default(),
            &PaneTerminalSizes::new(),
        )
        .unwrap();
        let mut persisted: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        persisted["sidebar_collapsed_tabs"] = serde_json::json!([
            {"device_id": "local", "checkout_id": "checkout:a", "tab_id": "t1"}
        ]);
        fs::write(&path, serde_json::to_vec(&persisted).unwrap()).unwrap();
        let (state, _, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        save(&path, &state, &PaneTerminalSizes::new()).unwrap();
        let rewritten: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(rewritten.get("sidebar_collapsed_tabs").is_none());
    }

    // PRD home-device-rail D-18: the Settings default agent is gone. A store
    // written before the remembered choice seeds it once from that field,
    // and the next save drops the field.
    #[test]
    fn a_stored_default_agent_seeds_the_remembered_choice_and_is_dropped() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_path_buf();
        let path = root.join("state.json");
        save(
            &path,
            &UiStateSnapshot::default(),
            &PaneTerminalSizes::new(),
        )
        .unwrap();
        let mut persisted: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        persisted.as_object_mut().unwrap().remove("agent_start");
        persisted["issue_settings"]["default_agent"] = serde_json::json!("codex");
        fs::write(&path, serde_json::to_vec(&persisted).unwrap()).unwrap();

        let (state, _, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(state.agent_start.kind.as_deref(), Some("codex"));
        assert!(state.agent_start.models.is_empty());

        save(&path, &state, &PaneTerminalSizes::new()).unwrap();
        let rewritten: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(rewritten["issue_settings"].get("default_agent").is_none());
        assert_eq!(rewritten["agent_start"]["kind"], "codex");

        // Once the choice is stored, an old field no longer decides it.
        let mut again = rewritten;
        again["issue_settings"]["default_agent"] = serde_json::json!("claude");
        fs::write(&path, serde_json::to_vec(&again).unwrap()).unwrap();
        assert_eq!(load(&path).0.agent_start.kind.as_deref(), Some("codex"));
    }

    #[test]
    fn read_records_survive_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_path_buf();
        let path = root.join("state.json");
        let mut state = UiStateSnapshot::default();
        state.pane_read_records.insert(
            "w1:p1".to_owned(),
            PaneReadRecord {
                state_change_seq: Some(7),
                session_id: Some("session-7".to_owned()),
                demand: "question".to_owned(),
                activity: "stopped".to_owned(),
                completed: false,
                descendant_signals: [crate::model::DescendantSignal {
                    pane_id: "w1:p2".to_owned(),
                    kind: "question".to_owned(),
                }]
                .into_iter()
                .collect(),
                server: Some("server-7".to_owned()),
                unread: true,
                checks_ended: None,
                human_turn: None,
                read_asks: Some(
                    ["attention:mission-1/fix#3".to_owned()]
                        .into_iter()
                        .collect(),
                ),
                views_opened: Some(1_788_871_000_000),
                operator_asked: Some(1_788_870_000_000),
            },
        );
        state.pane_completions.insert(
            "w1:p1".to_owned(),
            crate::model::PaneCompletion {
                session: Some("session-7".to_owned()),
                server: Some("server-7".to_owned()),
                state_change_seq: Some(7),
            },
        );
        // How long each row has waited survives too (PRD overview-request-view D-40).
        state.request_verbs.insert(
            "w1:p1".to_owned(),
            crate::request_view::VerbRecord {
                verb: crate::agent_state::RequestVerb::Answer,
                since_unix_ms: 1_790_000_000_000,
                result_opened_unix_ms: Some(1_790_000_100_000),
            },
        );
        save(&path, &state, &PaneTerminalSizes::new()).expect("state saves");

        let (reloaded, _sizes, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(reloaded.pane_read_records, state.pane_read_records);
        assert_eq!(reloaded.pane_completions, state.pane_completions);
        assert_eq!(reloaded.request_verbs, state.request_verbs);
    }

    #[test]
    fn read_records_written_before_session_identity_still_load() {
        let mut persisted = serde_json::to_value(UiStateSnapshot::default()).unwrap();
        persisted["pane_read_records"] = serde_json::json!({
            "w1:p1": {
                "state_change_seq": 41,
                "demand": "none",
                "activity": "stopped"
            }
        });

        let state: UiStateSnapshot = serde_json::from_value(persisted).unwrap();
        assert_eq!(state.pane_read_records["w1:p1"].session_id, None);
        // Nor the core's questions it read, which is judged as before.
        assert_eq!(state.pane_read_records["w1:p1"].read_asks, None);
        // Nor the operator's request it read, which takes any as not read.
        assert_eq!(state.pane_read_records["w1:p1"].operator_asked, None);
    }

    /// AC4. A store written before Hide owned the read axis still loads. Its
    /// missing record reads as everything unread, which is the honest answer,
    /// rather than discarding the operator's other settings.
    #[test]
    fn read_records_default_to_empty_on_an_older_store() {
        let source = br#"{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null}"#;
        let (state, _sizes, disposition) = decode(source);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert!(state.pane_read_records.is_empty());
    }

    /// A store written before Rename was recorded names no tab as the
    /// operator's, so no tab outlives its agents until it is renamed again;
    /// a recorded name survives a save and a load.
    #[test]
    fn operator_tab_names_load_empty_from_an_older_store_and_survive_a_save() {
        let older = br#"{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null}"#;
        let (mut state, _sizes, disposition) = decode(older);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert!(state.operator_tab_names.is_empty());

        state
            .operator_tab_names
            .insert("w1:t1".to_owned(), "Planning".to_owned());
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        save(&path, &state, &PaneTerminalSizes::new()).expect("state saves");
        let (reloaded, _sizes, _) = load(&path);
        assert_eq!(reloaded.operator_tab_names, state.operator_tab_names);
    }

    #[test]
    fn a_stored_sessions_mode_from_an_older_build_loads_and_is_not_saved_again() {
        // The Overview's Sessions/Memory switch is gone (PRD
        // project-memory-v2): its per-Project choice is read past and dropped.
        let older = br#"{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null,"sessions_mode_by_project":{"project-1":"memory"}}"#;
        let (state, _sizes, disposition) = decode(older);
        assert_eq!(disposition, LoadDisposition::Loaded);

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        save(&path, &state, &PaneTerminalSizes::new()).expect("state saves");
        assert!(
            !std::fs::read_to_string(&path)
                .unwrap()
                .contains("sessions_mode_by_project")
        );
    }

    #[test]
    fn valid_state_round_trips_through_the_stable_schema() {
        let source = br#"{"schema_version":1,"expanded_paths":["/repo/src"],"selected_path":"/repo/src/lib.rs","selected_pane_id":"p1"}"#;
        let (state, _sizes, disposition) = decode(source);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(state.expanded_paths, ["/repo/src"]);
        assert_eq!(state.selected_pane_id.as_deref(), Some("p1"));
        assert!(state.left_sidebar_visible);
        assert!(
            state.device_rail_visible,
            "a pre-rail-toggle store still shows the rail"
        );
        assert!(state.right_panel_visible);
        assert!(state.shortcut_bindings.is_empty());
    }

    /// A moved store's hint stays until a session takes it, and an ordinary
    /// store never carries the key.
    #[test]
    fn a_moved_stores_focus_hint_is_kept_until_taken_and_never_written_otherwise() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        let moved = UiStateSnapshot {
            focus_from_engine: true,
            ..UiStateSnapshot::default()
        };
        save(&path, &moved, &PaneTerminalSizes::new()).unwrap();
        assert!(load(&path).0.focus_from_engine);
        save(
            &path,
            &UiStateSnapshot::default(),
            &PaneTerminalSizes::new(),
        )
        .unwrap();
        assert!(
            !String::from_utf8(fs::read(&path).unwrap())
                .unwrap()
                .contains("focus_from_engine")
        );
        assert!(!load(&path).0.focus_from_engine);
    }

    #[test]
    fn panel_visibility_survives_save_and_relaunch_load() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_path_buf();
        let path = root.join("state.json");
        let state = UiStateSnapshot {
            left_sidebar_visible: false,
            device_rail_visible: false,
            right_panel_visible: false,
            ..UiStateSnapshot::default()
        };

        save(&path, &state, &PaneTerminalSizes::new()).expect("persist panel visibility");
        let (restored, _sizes, disposition) = load(&path);

        assert_eq!(disposition, LoadDisposition::Loaded);
        assert!(!restored.left_sidebar_visible);
        assert!(!restored.device_rail_visible);
        assert!(!restored.right_panel_visible);
        let _ = fs::remove_file(path);
        let _ = fs::remove_dir(root);
    }

    /// Stores written while the core kept a pet carry its fields; they load
    /// as any other field the build no longer reads.
    #[test]
    fn a_store_carrying_the_retired_pet_fields_still_loads() {
        let source = br#"{"schema_version":1,"expanded_paths":[],"selected_pane_id":"p1","pet_visible":false,"pet_origin":{"x":120.0,"y":640.0},"pet_shortcut":"command+option+p"}"#;
        let (state, _sizes, disposition) = decode(source);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(state.selected_pane_id.as_deref(), Some("p1"));
    }

    #[test]
    fn native_app_shortcuts_read_only_the_bindings_field() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_path_buf();
        let path = root.join("state.json");
        assert_eq!(
            read_native_app_shortcuts(&path),
            NativeAppShortcuts::Missing
        );

        // That store carries fields the core's own schema would refuse.
        fs::write(
            &path,
            br#"{"schema_version":7,"left_sidebar_visible":"yes","shortcut_bindings":{"toggle_zoom":"command+shift+return"}}"#,
        )
        .unwrap();
        assert_eq!(
            read_native_app_shortcuts(&path),
            NativeAppShortcuts::Found(BTreeMap::from([(
                "toggle_zoom".to_owned(),
                "command+shift+return".to_owned()
            )]))
        );

        fs::write(&path, br#"{"shortcut_bindings":["not","a","map"]}"#).unwrap();
        assert_eq!(
            read_native_app_shortcuts(&path),
            NativeAppShortcuts::Unreadable
        );
        let _ = fs::remove_file(path);
        let _ = fs::remove_dir(root);
    }

    #[test]
    fn shortcut_bindings_survive_save_and_relaunch_load() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_path_buf();
        let path = root.join("state.json");
        let mut state = UiStateSnapshot::default();
        state
            .shortcut_bindings
            .insert("split_right".to_owned(), "command+option+r".to_owned());
        state
            .browser_shortcut_bindings
            .insert("split_right".to_owned(), "alt+KeyR".to_owned());
        state.shortcut_bindings_imported = true;

        save(&path, &state, &PaneTerminalSizes::new()).expect("persist shortcut binding");
        let (restored, _sizes, disposition) = load(&path);

        assert_eq!(disposition, LoadDisposition::Loaded);
        assert!(restored.shortcut_bindings_imported);
        assert_eq!(
            restored
                .shortcut_bindings
                .get("split_right")
                .map(String::as_str),
            Some("command+option+r")
        );
        assert_eq!(
            restored
                .browser_shortcut_bindings
                .get("split_right")
                .map(String::as_str),
            Some("alt+KeyR")
        );
        let _ = fs::remove_file(path);
        let _ = fs::remove_dir(root);
    }

    #[test]
    fn workspace_collapse_survives_relaunch_without_changing_file_tree_expansion() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_path_buf();
        let path = root.join("state.json");
        let mut state = UiStateSnapshot {
            expanded_paths: vec!["/repo/src".to_owned()],
            collapsed_workspace_ids: vec!["workspace:alpha".to_owned()],
            collapsed_checkout_ids: vec!["checkout:main".to_owned()],
            expanded_checkout_ids: vec!["checkout:feature".to_owned()],
            ..UiStateSnapshot::default()
        };

        save(&path, &state, &PaneTerminalSizes::new())
            .expect("persist independent expansion state");
        let (restored, _sizes, disposition) = load(&path);

        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(restored.expanded_paths, ["/repo/src"]);
        assert_eq!(restored.collapsed_workspace_ids, ["workspace:alpha"]);
        assert_eq!(restored.collapsed_checkout_ids, ["checkout:main"]);
        assert_eq!(restored.expanded_checkout_ids, ["checkout:feature"]);

        state.expanded_paths.push("/repo/tests".to_owned());
        save(&path, &state, &PaneTerminalSizes::new())
            .expect("persist file tree expansion independently");
        let restored_again = load(&path).0;
        assert_eq!(restored_again.expanded_paths, ["/repo/src", "/repo/tests"]);
        assert_eq!(restored_again.collapsed_workspace_ids, ["workspace:alpha"]);
        assert_eq!(restored_again.collapsed_checkout_ids, ["checkout:main"]);

        let _ = fs::remove_file(path);
        let _ = fs::remove_dir(root);
    }

    /// B5, B12. Fold disclosure is independent at the project and device
    /// levels, survives a relaunch, and an older store defaults both closed.
    #[test]
    fn inactive_fold_expansion_survives_relaunch_and_defaults_closed() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_path_buf();
        let path = root.join("state.json");
        let fold = crate::guest_panes::GuestWorkFold {
            device_id: "macbook".to_owned(),
            folder: "/repo/alpha".to_owned(),
        };
        let state = UiStateSnapshot {
            expanded_inactive_checkout_project_paths: vec!["/repo/alpha".to_owned()],
            expanded_inactive_project_device_ids: vec!["local".to_owned()],
            folded_guest_work: vec![fold.clone()],
            ..UiStateSnapshot::default()
        };

        save(&path, &state, &PaneTerminalSizes::new()).expect("persist inactive fold expansion");
        let (restored, _sizes, disposition) = load(&path);

        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(
            restored.expanded_inactive_checkout_project_paths,
            ["/repo/alpha"]
        );
        assert_eq!(restored.expanded_inactive_project_device_ids, ["local"]);
        assert_eq!(restored.folded_guest_work, [fold]);

        let legacy = br#"{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null}"#;
        let (legacy_state, _sizes, legacy_disposition) = decode(legacy);
        assert_eq!(legacy_disposition, LoadDisposition::Loaded);
        assert!(
            legacy_state
                .expanded_inactive_checkout_project_paths
                .is_empty()
        );
        assert!(legacy_state.expanded_inactive_project_device_ids.is_empty());
        assert!(legacy_state.folded_guest_work.is_empty());

        let _ = fs::remove_file(path);
        let _ = fs::remove_dir(root);
    }

    /// PRD retire-hide-home D-04, D-08: a store the release before wrote, with
    /// a registration flagged `home`, loads that registration as it was stored
    /// (an ordinary pinned project) and one pending retirement for its device;
    /// the next save carries neither the flag nor a second entry, and the
    /// pending entry survives a relaunch until the helper answers.
    #[test]
    fn an_older_stores_home_flag_becomes_a_pending_retirement_once() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        let older = r#"{"schema_version":1,"expanded_paths":[],"workspace_registrations":[
            {"id":"workspace:home","label":"Home","path":"/Users/me/hide","device_id":"test-node","pinned":true,"home":true},
            {"id":"workspace:alpha","label":"Alpha","path":"/repo/alpha","device_id":"test-node"}]}"#;
        fs::write(&path, older).unwrap();

        let (state, sizes, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        let registered: Vec<_> = state
            .workspace_registrations
            .iter()
            .map(|registration| (registration.label.as_str(), registration.pinned))
            .collect();
        assert_eq!(registered, [("Home", true), ("Alpha", false)]);
        assert_eq!(
            state.home_retire,
            [crate::model::HomeRetirement {
                device_id: "test-node".to_owned(),
                registration_id: "workspace:home".to_owned(),
            }]
        );

        save(&path, &state, &sizes).unwrap();
        let written: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(
            written["workspace_registrations"]
                .as_array()
                .unwrap()
                .iter()
                .all(|registration| registration.get("home").is_none()),
            "{written}"
        );
        let (again, _, _) = load(&path);
        assert_eq!(again.home_retire, state.home_retire);
        assert_eq!(again.workspace_registrations, state.workspace_registrations);
    }

    /// B5. A pinned registration comes back pinned, and a store written before
    /// registrations carried the flag loads every project unpinned with no
    /// warning.
    #[test]
    fn registration_pin_survives_relaunch_and_an_older_store_loads_unpinned() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_path_buf();
        let path = root.join("state.json");
        let state = UiStateSnapshot {
            workspace_registrations: vec![WorkspaceRegistration {
                primary_checkout_id: None,
                id: "workspace:alpha".to_owned(),
                label: "Alpha".to_owned(),
                path: "/repo/alpha".to_owned(),
                device_id: "local".to_owned(),
                pinned: true,
                temporary: None,
            }],
            ..UiStateSnapshot::default()
        };

        save(&path, &state, &PaneTerminalSizes::new()).expect("persist the pin");
        let (restored, _sizes, disposition) = load(&path);

        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(
            restored.workspace_registrations,
            state.workspace_registrations
        );

        let older = br#"{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null,
            "workspace_registrations":[{"id":"workspace:alpha","label":"Alpha","path":"/repo/alpha","device_id":"test-node"}]}"#;
        let (older_state, _sizes, older_disposition) = decode(older);
        assert_eq!(older_disposition, LoadDisposition::Loaded);
        assert_eq!(older_state.workspace_registrations.len(), 1);
        assert!(!older_state.workspace_registrations[0].pinned);

        let _ = fs::remove_file(path);
        let _ = fs::remove_dir(root);
    }

    /// PRD overview-graph-remembered B1-B6, B15: the Overview map's choices
    /// survive a relaunch; a stored record this build cannot read is left
    /// out, the rest of the map's choices and of the UI state load, and the
    /// load says so; an unreadable value loads the defaults.
    #[test]
    fn the_overview_map_s_choices_survive_a_relaunch_and_an_unreadable_record_alone_is_dropped() {
        use crate::model::OverviewGraphChange;
        use crate::model::overview_graph_choices::OverviewGraphFocus;
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        let mut state = UiStateSnapshot {
            task_view: TaskView::Project,
            ..UiStateSnapshot::default()
        };
        for change in [
            serde_json::json!({"kind": "focus", "focus": "results", "include_resting": true}),
            serde_json::json!({"kind": "project_hidden", "project": {"device_id": "n", "workspace_id": "workspace:a"}, "hidden": true}),
            serde_json::json!({"kind": "project_folded", "project": {"device_id": "n", "workspace_id": "workspace:b"}, "folded": true}),
            serde_json::json!({"kind": "team_folded", "session": {"device_id": "n", "pane_id": "w1:p1", "session": "d"}, "folded": false}),
            serde_json::json!({"kind": "place", "scope": {"kind": "all", "device_id": "n"},
                "projects": [{"key": {"device_id": "n", "workspace_id": "workspace:b"}, "x": 120.5, "y": -40.0}],
                "sessions": [{"key": {"device_id": "n", "pane_id": "w1:p1", "session": "d"}, "x": 10.0, "y": 20.0}]}),
        ] {
            let change: OverviewGraphChange = serde_json::from_value(change).unwrap();
            state.overview_graph.apply(change).unwrap();
        }
        save(&path, &state, &PaneTerminalSizes::new()).expect("persist the map's choices");
        let (restored, _sizes, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(restored.overview_graph, state.overview_graph);
        assert_eq!(restored.overview_graph.focus, OverviewGraphFocus::Results);

        let mut stored: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        stored["overview_graph"]["hidden_projects"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"device_id": "n"}));
        let (partial, _sizes, disposition) = decode(&serde_json::to_vec(&stored).unwrap());
        assert_eq!(
            disposition,
            LoadDisposition::Unrecognized(vec![UnrecognizedField::OverviewGraph])
        );
        assert_eq!(partial.overview_graph, state.overview_graph);
        assert_eq!(partial.task_view, TaskView::Project);

        stored["overview_graph"] = serde_json::json!("not a map");
        let (unreadable, _sizes, disposition) = decode(&serde_json::to_vec(&stored).unwrap());
        assert_eq!(
            disposition,
            LoadDisposition::Unrecognized(vec![UnrecognizedField::OverviewGraph])
        );
        assert_eq!(unreadable.overview_graph, Default::default());
        assert_eq!(unreadable.task_view, TaskView::Project);
    }

    /// A wait on a target a later build added (as `memory` is to a build
    /// before it) is left out with one diagnostic, and every other wait, the
    /// store's counts and the rest of the core state still load (mission-151).
    #[test]
    fn a_stored_wait_this_build_cannot_read_is_left_out_and_the_rest_loads() {
        use crate::waits::{OwnedWait, WaitOwner, WaitTarget};
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        let mut state = UiStateSnapshot {
            task_view: TaskView::Project,
            ..UiStateSnapshot::default()
        };
        for target in [
            WaitTarget::Pr(12),
            WaitTarget::Memory(crate::waits::MemoryAsk::default()),
        ] {
            let id = state.waits.allocate();
            state.waits.waits.push(OwnedWait {
                id,
                owner: WaitOwner::Agent {
                    agent_id: "agent-1".into(),
                    actor: crate::delivery::Actor {
                        pane_id: "w1:p1".into(),
                        name: "a".into(),
                        kind: "claude".into(),
                        device_id: "here".into(),
                        session: None,
                    },
                },
                device: "here".into(),
                project: None,
                folder: None,
                target,
                created_at_unix_ms: 1,
                until_unix_ms: 2,
                branch_ahead: None,
                passed_head: None,
                ended: None,
            });
        }
        // A wait an automation holds keeps its owner across a restart.
        let id = state.waits.allocate();
        state.waits.waits.push(OwnedWait {
            id,
            owner: WaitOwner::Automation {
                automation: "auto-1".into(),
            },
            device: "here".into(),
            project: None,
            folder: Some("/work".into()),
            target: WaitTarget::Run(crate::waits::RunAsk::read("true", None, None).unwrap()),
            created_at_unix_ms: 1,
            until_unix_ms: crate::waits::NO_DEADLINE,
            branch_ahead: None,
            passed_head: None,
            ended: None,
        });
        save(&path, &state, &PaneTerminalSizes::new()).expect("persist the waits");
        let (restored, _sizes, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(restored.waits, state.waits);

        let mut stored: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        stored["waits"]["waits"][1]["target"] = serde_json::json!({"later": true});
        let (partial, _sizes, disposition) = decode(&serde_json::to_vec(&stored).unwrap());
        assert_eq!(
            disposition,
            LoadDisposition::Unrecognized(vec![UnrecognizedField::Waits])
        );
        let ids: Vec<&str> = partial
            .waits
            .waits
            .iter()
            .map(|wait| wait.id.as_str())
            .collect();
        assert_eq!(ids, ["wait-1", "wait-3"]);
        assert_eq!(
            partial.waits.next, 3,
            "a later wait never takes the left-out id"
        );
        assert_eq!(partial.task_view, TaskView::Project);

        stored["waits"] = serde_json::json!("not a store");
        let (unreadable, _sizes, disposition) = decode(&serde_json::to_vec(&stored).unwrap());
        assert_eq!(
            disposition,
            LoadDisposition::Unrecognized(vec![UnrecognizedField::Waits])
        );
        assert!(unreadable.waits.is_empty());
        assert_eq!(unreadable.task_view, TaskView::Project);
    }

    /// PRD sidebar-task-lens B3, D-25, D-48: the sidebar's lens and the 태스크
    /// view option survive a relaunch; a store written before them opens on
    /// the projects, by state; a value this build does not know loads the
    /// same way and says so.
    #[test]
    fn the_lens_and_view_option_survive_a_relaunch() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        let state = UiStateSnapshot {
            sidebar_lens: SidebarLens::Tasks,
            task_view: TaskView::Project,
            sidebar_project: Some(SidebarProject {
                device_id: "mini".to_owned(),
                workspace_id: "remote:mini:project:p".to_owned(),
            }),
            task_pr_only: true,
            sessions_expanded_agent_pane_ids: vec!["w1:p1".to_owned()],
            ..UiStateSnapshot::default()
        };
        save(&path, &state, &PaneTerminalSizes::new()).expect("persist the lens");
        let (restored, _sizes, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(restored.sidebar_lens, SidebarLens::Tasks);
        assert_eq!(restored.task_view, TaskView::Project);
        assert_eq!(restored.sidebar_project, state.sidebar_project);
        assert!(restored.task_pr_only);
        assert_eq!(restored.sessions_expanded_agent_pane_ids, ["w1:p1"]);

        let retired_prs = br#"{"schema_version":1,"sidebar_lens":"prs","expanded_paths":[],"selected_path":null,"selected_pane_id":null}"#;
        let (migrated_state, _sizes, migrated_disposition) = decode(retired_prs);
        assert_eq!(migrated_disposition, LoadDisposition::Loaded);
        assert_eq!(migrated_state.sidebar_lens, SidebarLens::Tasks);

        let older = br#"{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null}"#;
        let (older_state, _sizes, older_disposition) = decode(older);
        assert_eq!(older_disposition, LoadDisposition::Loaded);
        assert_eq!(older_state.sidebar_lens, SidebarLens::Projects);
        assert_eq!(older_state.task_view, TaskView::Status);
        assert_eq!(older_state.sidebar_project, None);
        assert!(!older_state.task_pr_only);
        assert_eq!(older_state.sidebar_sections, SidebarSections::default());
        assert!(older_state.moving_cards.is_empty());
    }

    /// Mission-170: sidebar section order, folded and hidden choices survive a
    /// relaunch; unknown section names and a hand-edited hidden `list` are
    /// dropped with a diagnostic while the rest of the store loads.
    #[test]
    fn sidebar_sections_survive_a_relaunch_and_repair_unrecognized_entries() {
        use crate::model::SidebarSection;
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        let sections = SidebarSections {
            order: vec![
                SidebarSection::List,
                SidebarSection::Shortcuts,
                SidebarSection::Bots,
            ],
            folded: vec![SidebarSection::Shortcuts, SidebarSection::List],
            hidden: vec![SidebarSection::Bots],
        };
        let state = UiStateSnapshot {
            sidebar_sections: sections.clone(),
            ..UiStateSnapshot::default()
        };
        save(&path, &state, &PaneTerminalSizes::new()).expect("persist sidebar sections");
        let (restored, _sizes, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(restored.sidebar_sections, sections);

        // Hand-edited store with an unknown section and `list` in `hidden`.
        let repaired_json = br#"{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null,"sidebar_sections":{"order":["bots","future","list"],"folded":["bots","future"],"hidden":["list","shortcuts"]}}"#;
        let (repaired, _sizes, disposition) = decode(repaired_json);
        assert_eq!(
            disposition,
            LoadDisposition::Unrecognized(vec![UnrecognizedField::SidebarSections])
        );
        assert_eq!(
            repaired.sidebar_sections.order,
            vec![
                SidebarSection::Bots,
                SidebarSection::List,
                SidebarSection::Shortcuts
            ]
        );
        assert_eq!(repaired.sidebar_sections.folded, vec![SidebarSection::Bots]);
        assert_eq!(
            repaired.sidebar_sections.hidden,
            vec![SidebarSection::Shortcuts]
        );

        let bad_json = br#"{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null,"sidebar_sections":"invalid"}"#;
        let (fallback, _sizes, disposition) = decode(bad_json);
        assert_eq!(
            disposition,
            LoadDisposition::Unrecognized(vec![UnrecognizedField::SidebarSections])
        );
        assert_eq!(fallback.sidebar_sections, SidebarSections::default());
    }

    /// PRD lane-desk-pair-view D-18, B34, B35: an older build's 보기 slots,
    /// the one in front and each pane's, load as cards moving onto their
    /// pane's tray, a card that does not read left out and said; the slot
    /// fields are never written again, and cards not moved yet are kept in
    /// their own field until they are.
    #[test]
    fn an_older_slot_loads_as_cards_moving_to_their_panes_tray_and_is_not_written_again() {
        use crate::model::{DetailItem, MovingCards};
        let older = br#"{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null,
            "detail":{"items":[{"kind":"pull_request","workspace_id":"w","number":7},{"kind":"tab"}],"shown":true},
            "detail_pane":"w1:p1",
            "detail_panes":[{"pane":"w1:p2","slot":{"items":[{"kind":"mission","mission":"mission-4"}],"shown":false}}]}"#;
        let (state, _sizes, disposition) = decode(older);
        assert_eq!(
            disposition,
            LoadDisposition::Unrecognized(vec![UnrecognizedField::Detail])
        );
        assert_eq!(
            state.moving_cards,
            vec![
                MovingCards {
                    pane: Some("w1:p1".into()),
                    cards: vec![DetailItem::PullRequest {
                        workspace_id: "w".into(),
                        number: 7
                    }],
                    shown: true,
                },
                MovingCards {
                    pane: Some("w1:p2".into()),
                    cards: vec![DetailItem::Mission {
                        mission: "mission-4".into()
                    }],
                    shown: false,
                },
            ]
        );

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        save(&path, &state, &PaneTerminalSizes::new()).unwrap();
        let written: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for retired in ["detail", "detail_pane", "detail_panes"] {
            assert!(written.get(retired).is_none(), "{retired} is not written");
        }
        let (reloaded, _sizes, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(reloaded.moving_cards, state.moving_cards);

        let moved = UiStateSnapshot::default();
        save(&path, &moved, &PaneTerminalSizes::new()).unwrap();
        let written: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(written.get("moving_cards").is_none());
    }

    /// Practice-mode progress survives a relaunch; a store written before it
    /// loads empty, and an entry this build cannot read is dropped while the
    /// rest of the store, and the other chapters, still load.
    #[test]
    fn practice_progress_survives_a_relaunch_and_a_bad_entry_is_dropped() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        let mut state = UiStateSnapshot {
            task_view: TaskView::Project,
            ..UiStateSnapshot::default()
        };
        state.practice.insert(
            "first-agent".to_owned(),
            PracticeProgress {
                version: 2,
                step: 5,
                finished: false,
            },
        );
        state.practice.insert(
            "tour".to_owned(),
            PracticeProgress {
                version: 1,
                step: 255,
                finished: true,
            },
        );
        state.practice_invite_closed = true;
        save(&path, &state, &PaneTerminalSizes::new()).expect("persist the progress");
        let (restored, _sizes, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(restored.practice, state.practice);
        assert!(restored.practice_invite_closed);

        let older = br#"{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null}"#;
        let (older_state, _sizes, older_disposition) = decode(older);
        assert_eq!(older_disposition, LoadDisposition::Loaded);
        assert!(older_state.practice.is_empty());
        assert!(!older_state.practice_invite_closed);

        let mut stored: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        stored["practice"]["broken"] = serde_json::json!({"version": "two"});
        stored["practice"]["Bad Id"] =
            serde_json::json!({"version": 1, "step": 0, "finished": false});
        stored["practice"]["far"] =
            serde_json::json!({"version": 1, "step": 256, "finished": false});
        stored["practice"]["extra"] =
            serde_json::json!({"version": 1, "step": 0, "finished": false, "later": 1});
        let (partial, _sizes, disposition) = decode(&serde_json::to_vec(&stored).unwrap());
        assert_eq!(
            disposition,
            LoadDisposition::Unrecognized(vec![UnrecognizedField::Practice])
        );
        assert_eq!(partial.practice, state.practice);
        assert_eq!(partial.task_view, TaskView::Project);

        stored["practice"] = serde_json::json!(["not", "a", "map"]);
        let (unreadable, _sizes, disposition) = decode(&serde_json::to_vec(&stored).unwrap());
        assert_eq!(
            disposition,
            LoadDisposition::Unrecognized(vec![UnrecognizedField::Practice])
        );
        assert!(unreadable.practice.is_empty());
        assert_eq!(unreadable.task_view, TaskView::Project);

        let many: serde_json::Map<String, serde_json::Value> = (0..65)
            .map(|index| {
                (
                    format!("c{index:02}"),
                    serde_json::json!({"version": 1, "step": 0, "finished": false}),
                )
            })
            .collect();
        stored["practice"] = serde_json::Value::Object(many);
        let (capped, _sizes, disposition) = decode(&serde_json::to_vec(&stored).unwrap());
        assert_eq!(
            disposition,
            LoadDisposition::Unrecognized(vec![UnrecognizedField::Practice])
        );
        assert_eq!(capped.practice.len(), PRACTICE_CHAPTER_LIMIT);
    }

    /// Settings › Mission survives a relaunch, and a value this build
    /// cannot read (a later build's field, a cap out of range) loads the
    /// defaults and says so while every other stored choice still loads.
    /// A 권한 survives a save, and one this build cannot read asks every
    /// time rather than widening to the default full access.
    #[test]
    fn an_agent_permission_this_build_cannot_read_asks_every_time_and_the_rest_loads() {
        use crate::agent_permission::AgentPermission;
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        let mut state = UiStateSnapshot::default();
        state
            .agent_permissions
            .insert("claude-code".into(), AgentPermission::Ask);
        state.device_agent_permissions.insert(
            "mini".into(),
            [(
                "codex".to_owned(),
                AgentPermission::custom("--full-auto").unwrap(),
            )]
            .into(),
        );
        save(&path, &state, &PaneTerminalSizes::new()).expect("persist the choices");
        let (restored, _sizes, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(restored.agent_permissions, state.agent_permissions);
        assert_eq!(
            restored.device_agent_permissions,
            state.device_agent_permissions
        );

        let stored = r#"{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null,
            "sidebar_lens":"tasks","agent_permissions":{"codex":{"mode":"later_mode"},"grok":{"mode":"ask"}},
            "device_agent_permissions":{"mini":{"omp":"full"}}}"#;
        let (state, _sizes, disposition) = decode(stored.as_bytes());
        assert_eq!(
            disposition,
            LoadDisposition::Unrecognized(vec![UnrecognizedField::AgentPermissions])
        );
        assert_eq!(state.agent_permissions["codex"], AgentPermission::Ask);
        assert_eq!(state.agent_permissions["grok"], AgentPermission::Ask);
        assert_eq!(
            state.device_agent_permissions["mini"]["omp"],
            AgentPermission::Ask
        );
        assert_eq!(state.sidebar_lens, SidebarLens::Tasks);
    }

    /// A store from before 사용 한도 무시 holds every agent to its limit, and
    /// one where none is ignored is written as that build wrote it.
    #[test]
    fn a_store_from_before_ignored_usage_limits_ignores_none() {
        let stored = r#"{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null}"#;
        let (state, _sizes, disposition) = decode(stored.as_bytes());
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert!(state.agent_usage_limit_ignored.is_empty());

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        save(&path, &state, &PaneTerminalSizes::new()).expect("persist the state");
        assert!(
            !fs::read_to_string(&path)
                .unwrap()
                .contains("agent_usage_limit_ignored")
        );
    }

    /// A stored 사용 한도 무시 this build cannot read costs that entry alone:
    /// the agent is held to its limit, and the readable entry and the
    /// operator's other choices, a 권한 to be asked above all, load and are
    /// saved as they were.
    #[test]
    fn an_ignored_usage_limit_this_build_cannot_read_is_left_out_and_the_rest_loads() {
        use crate::agent_permission::AgentPermission;
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        let load_with = |ignored: serde_json::Value| {
            let stored = serde_json::json!({
                "schema_version": UI_STATE_SCHEMA_VERSION,
                "expanded_paths": [],
                "selected_path": null,
                "selected_pane_id": null,
                "sidebar_lens": "tasks",
                "agent_permissions": {"claude-code": {"mode": "ask"}},
                "agent_usage_limit_ignored": ignored,
            });
            fs::write(&path, stored.to_string()).unwrap();
            let (state, _sizes, disposition) = load(&path);
            assert_eq!(state.agent_permissions["claude-code"], AgentPermission::Ask);
            assert_eq!(state.sidebar_lens, SidebarLens::Tasks);
            (state, disposition)
        };
        let unread =
            || LoadDisposition::Unrecognized(vec![UnrecognizedField::AgentUsageLimitIgnored]);

        let (state, disposition) = load_with(serde_json::json!(["codex"]));
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(state.agent_usage_limit_ignored, ["codex".to_owned()].into());

        // Beside it: no text, an agent whose weekly usage Hide does not read,
        // one it does not know, and a spelling the core never writes.
        for bad in [
            serde_json::json!(null),
            serde_json::json!({"codex": true}),
            serde_json::json!("omp"),
            serde_json::json!("gemini-cli"),
            serde_json::json!("claude"),
        ] {
            let (state, disposition) = load_with(serde_json::json!(["codex", bad]));
            assert_eq!(disposition, unread(), "{bad}");
            assert_eq!(state.agent_usage_limit_ignored, ["codex".to_owned()].into());
            save(&path, &state, &PaneTerminalSizes::new()).expect("persist what loaded");
            let saved: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(
                saved["agent_usage_limit_ignored"],
                serde_json::json!(["codex"])
            );
            assert_eq!(
                saved["agent_permissions"],
                serde_json::json!({"claude-code": {"mode": "ask"}})
            );
        }

        for bad in [
            serde_json::json!(null),
            serde_json::json!("codex"),
            serde_json::json!({"codex": true}),
        ] {
            let (state, disposition) = load_with(bad.clone());
            assert_eq!(disposition, unread(), "{bad}");
            assert!(state.agent_usage_limit_ignored.is_empty());
        }
    }

    #[test]
    fn only_a_node_that_dials_in_is_read_as_a_dialing_node() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("core-state.json");
        assert_eq!(dialing_nodes(&path).unwrap(), Vec::<String>::new());
        let key = "ab".repeat(32);
        fs::write(
            &path,
            serde_json::json!({
                "schema_version": UI_STATE_SCHEMA_VERSION,
                "expanded_paths": [],
                "selected_path": null,
                "selected_pane_id": null,
                "device_registrations": [
                    {"id": "macbook", "label": "MacBook", "inbound": true},
                    {"id": "mini", "label": "mini", "ssh_alias": "mini-host"},
                    {"id": "studio", "label": "studio", "peer_key": key, "peer_switched": true},
                ],
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(dialing_nodes(&path).unwrap(), ["macbook"]);
        fs::write(&path, "{").unwrap();
        assert!(dialing_nodes(&path).is_err());
    }

    #[test]
    fn agent_permissions_stored_as_something_else_ask_for_every_agent_on_every_machine() {
        use crate::agent_permission::AgentPermission;
        let stored = r#"{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null,
            "device_registrations":[{"id":"mini","label":"mini","ssh_alias":"mini-host"}],
            "agent_permissions":["claude-code"],"device_agent_permissions":"full"}"#;
        let (state, _sizes, disposition) = decode(stored.as_bytes());
        assert_eq!(
            disposition,
            LoadDisposition::Unrecognized(vec![UnrecognizedField::AgentPermissions])
        );
        let asks = |permissions: &crate::agent_permission::AgentPermissions| {
            ["claude-code", "codex", "grok", "omp", "antigravity", "pi"]
                .into_iter()
                .all(|agent| permissions.get(agent) == Some(&AgentPermission::Ask))
        };
        assert!(
            asks(&state.agent_permissions),
            "{:?}",
            state.agent_permissions
        );
        assert_eq!(
            state.device_agent_permissions.keys().collect::<Vec<_>>(),
            ["mini"]
        );
        assert!(asks(&state.device_agent_permissions["mini"]));
    }

    #[test]
    fn conductor_settings_this_build_cannot_read_load_the_defaults_and_keep_the_rest() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        let mut state = UiStateSnapshot::default();
        state.conductor_settings.concurrency = 6;
        save(&path, &state, &PaneTerminalSizes::new()).expect("persist the settings");
        let (restored, _sizes, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(restored.conductor_settings.concurrency, 6);

        for settings in [
            r#"{"concurrency":3,"later_field":true}"#,
            r#"{"concurrency":99}"#,
        ] {
            let stored = format!(
                r#"{{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null,
                "sidebar_lens":"tasks","conductor_settings":{settings}}}"#
            );
            let (state, _sizes, disposition) = decode(stored.as_bytes());
            assert_eq!(
                disposition,
                LoadDisposition::Unrecognized(vec![UnrecognizedField::ConductorSettings]),
                "{settings}"
            );
            assert_eq!(
                state.conductor_settings,
                crate::missions::ConductorSettings::default()
            );
            assert_eq!(state.sidebar_lens, SidebarLens::Tasks);
        }
    }

    /// Settings › Mission kept before verification strength reads as
    /// `normal`, whatever its review and verify defaults said.
    #[test]
    fn conductor_settings_from_before_verification_strength_read_as_normal() {
        let check = |other_vendor: bool| {
            format!(
                r#"{{"mode":"many","rule":"majority","count":3,"agent":"codex","model":null,"effort":"high","other_vendor":{other_vendor}}}"#
            )
        };
        for checkers in [
            format!(r#"{{"review":{},"verify":{}}}"#, check(true), check(false)),
            "{}".to_owned(),
        ] {
            let stored = format!(
                r#"{{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null,
                "conductor_settings":{{"concurrency":3,"default_scope":"merge","candidates":[],"checkers":{checkers}}}}}"#
            );
            let (state, _sizes, disposition) = decode(stored.as_bytes());
            assert_eq!(disposition, LoadDisposition::Loaded, "{checkers}");
            let settings = &state.conductor_settings;
            assert_eq!(
                (settings.concurrency, settings.default_scope),
                (3, crate::missions::MissionScope::Merge)
            );
            assert_eq!(
                settings.default_strength,
                crate::missions::Strength::Normal,
                "{checkers}"
            );
        }
    }

    /// Settings › Mission kept before the cleanup switch, in either stored
    /// shape, reads with the switch on, and the switch off survives a save.
    /// The first shape still carries the switch for a checker of another
    /// kind, which is left behind on load and not written again.
    #[test]
    fn mission_settings_from_before_the_cleanup_switch_read_it_on() {
        for settings in [
            r#"{"concurrency":3,"default_scope":"merge","candidates":[],"default_strength":"fast","other_vendor":false}"#,
            r#"{"concurrency":3,"default_scope":"merge","candidates":[],"checkers":{}}"#,
        ] {
            let stored = format!(
                r#"{{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null,
                "conductor_settings":{settings}}}"#
            );
            let (state, _sizes, disposition) = decode(stored.as_bytes());
            assert_eq!(disposition, LoadDisposition::Loaded, "{settings}");
            assert_eq!(state.conductor_settings.concurrency, 3, "{settings}");
            assert!(state.conductor_settings.clean_merged, "{settings}");
        }
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        let mut state = UiStateSnapshot::default();
        state.conductor_settings.clean_merged = false;
        save(&path, &state, &PaneTerminalSizes::new()).expect("persist the settings");
        // The map's default direction is not written, so a build from before it reads this file.
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(!written.contains("map_flow"));
        assert!(!written.contains("other_vendor"));
        let (restored, _sizes, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert!(!restored.conductor_settings.clean_merged);
        assert_eq!(
            restored.conductor_settings.map_flow,
            crate::missions::MapFlow::Down
        );
        state.conductor_settings.map_flow = crate::missions::MapFlow::Across;
        save(&path, &state, &PaneTerminalSizes::new()).expect("persist the turned map");
        let (restored, _sizes, disposition) = load(&path);
        assert_eq!(disposition, LoadDisposition::Loaded);
        assert_eq!(
            restored.conductor_settings.map_flow,
            crate::missions::MapFlow::Across
        );
    }

    /// Settings › Mission kept while it stored the two warning thresholds,
    /// which no edit could change, still loads with every other field it
    /// kept, a value outside their old range too, and is saved without them.
    #[test]
    fn mission_settings_kept_with_the_warning_thresholds_load_without_them() {
        for warnings in [
            r#""warn_review_fails":2,"warn_quiet_minutes":90"#,
            r#""warn_quiet_minutes":0"#,
        ] {
            let source = format!(
                r#"{{"schema_version":1,"expanded_paths":[],"selected_path":null,"selected_pane_id":null,
                "conductor_settings":{{"concurrency":3,"default_scope":"merge","candidates":[],"default_strength":"fast","other_vendor":false,"clean_merged":true,{warnings}}}}}"#
            );
            let (state, _sizes, disposition) = decode(source.as_bytes());
            assert_eq!(disposition, LoadDisposition::Loaded, "{warnings}");
            let settings = &state.conductor_settings;
            assert_eq!(settings.concurrency, 3);
            assert_eq!(settings.default_scope, crate::missions::MissionScope::Merge);
            assert_eq!(settings.default_strength, crate::missions::Strength::Fast);
            let saved = serde_json::to_string(settings).unwrap();
            assert!(!saved.contains("warn_"), "{saved}");
            assert!(!saved.contains("other_vendor"), "{saved}");
        }
    }

    /// The store the 1.2.1 daemon wrote (an isolated run of that release),
    /// with the hint a 1.2.1 core move's rekey adds, loads with the hint and
    /// is read under its 1.2.1 key and saved back under the engine name, which
    /// is the only key this build writes.
    #[test]
    fn a_moved_store_release_1_2_1_wrote_is_saved_under_the_engine_key() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("core-state.json");
        fs::write(
            &path,
            include_str!("../tests/fixtures/release-1.2.1/core-state-moved.json"),
        )
        .unwrap();
        let (state, sizes, _) = load(&path);
        assert!(state.focus_from_engine);
        save(&path, &state, &sizes).unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["focus_from_engine"], serde_json::json!(true));
        assert!(saved.get("focus_from_herdr").is_none());
    }
}

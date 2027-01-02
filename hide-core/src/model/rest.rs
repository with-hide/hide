//! Immutable semantic sections shared by transports and internal readers.
use super::rest_patch::RestPatch;
use super::*;
use serde::ser::SerializeMap;

#[derive(Clone, Debug)]
pub struct Retained<T> {
    pub value: Arc<T>,
    pub revision: u64,
    generation: Option<u64>,
}

impl<T: Clone + PartialEq> Retained<T> {
    fn capture(value: &T, previous: Option<&Self>, revision: u64, generation: Option<u64>) -> Self {
        if let Some(previous) = previous
            && (generation.is_some() && previous.generation == generation
                || generation.is_none()
                    && previous.generation.is_none()
                    && previous.value.as_ref() == value)
        {
            return previous.clone();
        }
        Self {
            value: Arc::new(value.clone()),
            revision,
            generation,
        }
    }
}

macro_rules! generation {
    () => {
        None
    };
    ($value:expr) => {
        $value
    };
}

impl<T> std::ops::Deref for Retained<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T: Serialize> Serialize for Retained<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value.serialize(serializer)
    }
}

/// A section field's key on the wire: its name, or the `as` name a field
/// renamed since keeps, so the section keeps the key it had on the wire.
macro_rules! wire_key {
    ($field:ident) => {
        stringify!($field)
    };
    ($field:ident $wire:literal) => {
        $wire
    };
}

/// Each field has one semantic replacement and one stamp. This is a fixed
/// projection of the supported snapshot; the rows inside a field are the
/// patch's ([`RestPatch`]).
macro_rules! section {
    // A section that carries its snapshot whole. Naming every field of the
    // snapshot makes one the section does not list a compile error, where
    // it used to be a value no window ever got: a field serde leaves out
    // while it is empty is missing from both sides of a comparison of keys
    // (the paired machines).
    (whole $name:ident, $source:ident, $s:ident,
     { $($field:ident: $ty:ty => $value:expr),* $(,)? }) => {
        section!($name, $source, $s, { $($field: $ty => $value),* }, {});
        const _: fn(&$source) = |snapshot| {
            let $source { $($field: _),* } = snapshot;
        };
    };
    ($name:ident, $source:ty, $s:ident,
     { $($field:ident $(as $wire:literal)?: $ty:ty => $value:expr $(; generation $generation:expr)?),* $(,)? },
     { $($group:ident: $group_ty:ident => $group_source:expr),* $(,)? }) => {
        #[derive(Clone, Debug)]
        pub struct $name {
            $(pub $field: Retained<$ty>,)*
            $(pub $group: $group_ty,)*
        }
        impl $name {
            pub fn capture($s: &$source, previous: Option<&Self>, revision: u64) -> Self {
                Self {
                    $($field: Retained::capture(&$value, previous.map(|old| &old.$field), revision, generation!($($generation)?)),)*
                    $($group: $group_ty::capture(&$group_source, previous.map(|old| &old.$group), revision),)*
                }
            }
            pub fn revision(&self) -> u64 {
                let mut revision = 0;
                $(revision = revision.max(self.$field.revision);)*
                $(revision = revision.max(self.$group.revision());)*
                revision
            }
            fn write<S: serde::Serializer>(&self, serializer: S, have: u64, form: RestForm) -> Result<S::Ok, S::Error> {
                let mut map = serializer.serialize_map(None)?;
                $(if self.$field.revision > have {
                    if !self.omits(wire_key!($field $($wire)?), form) {
                        map.serialize_entry(wire_key!($field $($wire)?), self.$field.value.as_ref())?;
                    }
                })*
                $(if self.$group.revision() > have {
                    map.serialize_entry(stringify!($group), &SectionWire { section: &self.$group, have, form })?;
                })*
                map.end()
            }
        }
        impl Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                self.write(serializer, 0, RestForm::Fields)
            }
        }
        /// Of the whole section; a change sends the fields that moved.
        #[cfg(test)]
        impl JsonSchema for $name {
            fn schema_name() -> std::borrow::Cow<'static, str> {
                stringify!($name).into()
            }
            fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
                let mut fields = serde_json::Map::new();
                $(fields.insert(wire_key!($field $($wire)?).into(), generator.subschema_for::<$ty>().into());)*
                $(fields.insert(stringify!($group).into(), generator.subschema_for::<$group_ty>().into());)*
                let names: Vec<&String> = fields.keys().collect();
                schemars::json_schema!({ "type": "object", "required": names, "properties": fields })
            }
        }
        impl Serialize for SectionWire<'_, $name> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                self.section.write(serializer, self.have, self.form)
            }
        }
    }
}

/// How a reader takes `rest`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RestForm {
    /// Every field, by a reader that never negotiated.
    Legacy,
    /// The changed fields, each whole.
    Fields,
    /// The changed fields but those a [`RestPatch`] beside them carries.
    Rows,
}

struct SectionWire<'a, T> {
    section: &'a T,
    have: u64,
    form: RestForm,
}

section!(whole NavigatorSections, NavigatorSnapshot, s, {
    agent_scope: crate::agent_state::Scope => s.agent_scope,
    notices: crate::agent_state::Notices => s.notices,
    siblings_shown: usize => s.siblings_shown,
    root_path: Option<String> => s.root_path,
    changes_root_path: Option<String> => s.changes_root_path,
    focused_device_id: Option<String> => s.focused_device_id,
    focused_workspace_id: Option<String> => s.focused_workspace_id,
    focused_checkout_id: Option<String> => s.focused_checkout_id,
    devices: Vec<DeviceSnapshot> => s.devices,
    peers: Vec<crate::peer_machines::PeerMachine> => s.peers,
    own_updates: Option<crate::peer_machines::OwnUpdates> => s.own_updates,
    guest_panes: Vec<crate::guest_panes::GuestPanes> => s.guest_panes,
    peer_work: Vec<crate::peer_work::PeerWork> => s.peer_work,
    workspaces: Vec<WorkspaceSnapshot> => s.workspaces,
    task_board: Option<crate::tasks::TaskBoardSnapshot> => s.task_board,
    inactive_projects: Vec<InactiveProjectGroupSnapshot> => s.inactive_projects,
    agents: Vec<SidebarAgentSnapshot> => s.agents,
    hide_ai_checkouts: Vec<HideAiCheckoutSnapshot> => s.hide_ai_checkouts,
    sleeping_sessions: Vec<crate::agent_sleep::SleepingSessionSnapshot> => s.sleeping_sessions,
    archived_sessions: Vec<crate::session_archive::ArchivedSessionSnapshot> => s.archived_sessions,
});

section!(whole TerminalSections, TerminalSnapshot, s, {
    pane_id: Option<String> => s.pane_id,
    closed: bool => s.closed,
    exit_code: Option<i32> => s.exit_code,
    panes: Vec<TerminalPaneSnapshot> => s.panes,
    input_requests: Vec<InputRequestSnapshot> => s.input_requests,
    headers: BTreeMap<String, crate::agent_state::header::Header> => s.headers,
});

section!(whole StatusSections, StatusSnapshot, s, {
    start_profiles: BTreeMap<String, StartProfilesSnapshot> => s.start_profiles,
    server_discovery: ServerDiscoverySnapshot => s.server_discovery,
    tab_rename: Option<TabRenameSnapshot> => s.tab_rename,
    session_rename: Option<SessionRenameSnapshot> => s.session_rename,
    mission_rename: Option<MissionRenameSnapshot> => s.mission_rename,
    engine: ProviderStatusSnapshot => s.engine,
    herdr_import: Option<HerdrImportSnapshot> => s.herdr_import,
    herdr_import_devices: Vec<HerdrImportSnapshot> => s.herdr_import_devices,
    remote: Vec<RemoteStatusSnapshot> => s.remote,
    environment: Vec<EnvironmentStatusSnapshot> => s.environment,
    agent_hooks: AgentHooksSnapshot => s.agent_hooks,
    background_ai: BackgroundAiSnapshot => s.background_ai,
    ssh_hosts: SshHostsSnapshot => s.ssh_hosts,
    machine_profiles: MachineProfilesSnapshot => s.machine_profiles,
    diagnostics: Vec<DiagnosticSnapshot> => s.diagnostics,
    last_error: Option<LastErrorSnapshot> => s.last_error,
    async_operations: Vec<AsyncOperationSnapshot> => s.async_operations,
    pane_move_preview: Option<PaneMovePreviewSnapshot> => s.pane_move_preview,
    pane_focus_request: Option<PaneFocusRequestSnapshot> => s.pane_focus_request,
    browser_opens: Vec<BrowserOpenReceiptSnapshot> => s.browser_opens,
    stray_hand_offs: Vec<StrayHandOffSnapshot> => s.stray_hand_offs,
    project_adds: Vec<ProjectAddReceiptSnapshot> => s.project_adds,
    agent_definitions: Option<AgentDefinitionsSnapshot> => s.agent_definitions,
    agent_profile_answer: Option<crate::agent_profiles::ProfileAnswer> => s.agent_profile_answer,
    account_sign_in: Option<AccountSignInSnapshot> => s.account_sign_in,
    settings_copy: BTreeMap<String, crate::settings_copy::SettingsCopy> => s.settings_copy,
    store_answers: Vec<StoreAnswer> => s.store_answers,
    store_asks: Vec<crate::runtime::StoreAskSnapshot> => s.store_asks,
});

section!(RestSections, Snapshot, s, {
    delivery_watches: Vec<crate::delivery::watch::View> => s.delivery_watches,
    overview_graph: OverviewGraphSnapshot => s.overview_graph,
    missions: crate::runtime::missions::MissionsSnapshot => s.missions,
    mission_events: crate::runtime::mission_events::MissionEventsSnapshot => s.mission_events,
    mission_brief: crate::runtime::mission_brief::MissionBriefSnapshot => s.mission_brief,
    turn_answer: crate::runtime::turn_answer::TurnAnswerReadSnapshot => s.turn_answer,
    plans: crate::runtime::plans::PlansSnapshot => s.plans,
    sessions: SessionsSnapshot => s.sessions,
    card: CheckoutCardSnapshot => s.card,
    git_worktrees: Option<ProjectWorktreesSnapshot> => s.git_worktrees,
    git_worktrees_loading: bool => s.git_worktrees_loading,
    git_worktrees_remote: bool => s.git_worktrees_remote,
    remains: Option<RemainsSnapshot> => s.remains,
    worktree_removal: Option<WorktreeRemovalSnapshot> => s.worktree_removal,
    task_operation: Option<TaskOperationSnapshot> => s.task_operation,
    repository_clone: Option<RepositoryCloneSnapshot> => s.repository_clone,
    explorer_operation: Option<ExplorerOperationSnapshot> => s.explorer_operation,
    issue_work: IssueWorkSnapshot => s.issue_work,
    pr_work: PrWorkSnapshot => s.pr_work,
    overlay: OverlaySnapshot => s.overlay,
    tab: TabSnapshot => s.tab,
    connection: ConnectionSnapshot => s.connection,
    zoomed: Option<String> => s.zoomed,
    focused: FocusedSnapshot => s.focused,
    pane_layouts: Vec<PaneLayoutSnapshot> => s.pane_layouts,
    pane_floor: PaneFloorSnapshot => s.pane_floor,
    ui_state: UiStateSnapshot => s.ui_state,
    ime: ImeSnapshot => s.ime,
    recent_closed: RecentClosedSnapshot => s.recent_closed,
    workspace_view: Option<WorkspaceViewSnapshot> => s.workspace_view,
    desk_view: Option<DeskViewSnapshot> => s.desk_view,
    browser_views: Vec<BrowserViewInventoryRow> => s.browser_views; generation s.browser_views_revision,
    browser_scopes: Vec<BrowserAreaScopeRow> => s.browser_scopes; generation s.browser_views_revision,
    external_grants: Vec<String> => s.external_grants; generation s.browser_views_revision,
}, {
    navigator: NavigatorSections => s.navigator,
    terminal: TerminalSections => s.terminal,
    status: StatusSections => s.status,
});

pub struct RestWire<'a> {
    pub rest: &'a RestSections,
    pub have_revision: u64,
    pub form: RestForm,
}

impl Serialize for RestWire<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.rest.write(serializer, self.have_revision, self.form)
    }
}

impl RestSections {
    fn omits(&self, field: &str, form: RestForm) -> bool {
        // A legacy complete rest omitted an absent Workspace.
        form == RestForm::Legacy
            && (field == "workspace_view" && self.workspace_view.is_none()
                || field == "desk_view" && self.desk_view.is_none())
    }
}
impl NavigatorSections {
    fn omits(&self, field: &str, form: RestForm) -> bool {
        form == RestForm::Rows && RestPatch::carries(field)
    }
}
impl TerminalSections {
    fn omits(&self, _: &str, _: RestForm) -> bool {
        false
    }
}
impl StatusSections {
    fn omits(&self, field: &str, form: RestForm) -> bool {
        form == RestForm::Rows && RestPatch::carries(field)
    }
}

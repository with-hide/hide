pub mod access;
#[cfg(test)]
mod agent_adapter_contract_tests;
mod agent_find;
pub mod agent_profiles;
#[cfg(test)]
mod test_tables;
/// The one spelling of an id the core scopes to a device.
pub use hide_node_link::address;
pub mod agent_hooks;
mod agent_permission;
mod agent_sleep;
mod agent_sleep_engine;
mod agent_start;
pub mod agent_state;
mod ai;
pub mod automations;
mod changes;
mod checkout_git;
mod checkout_owner;
mod checkout_start;
mod code_host;
pub use code_host::{
    ChangeRequestPlace, ChangedFile, ChangedFileFailure, ChangedLines, WrittenChangeRequest,
    change_request_name, written_change_request,
};
mod agent_commands;
mod codex_launch;
mod composer_checks;
mod composer_store;
pub mod coordination;
pub mod core_calls;
pub mod dag;
pub mod dashboard;
pub mod dashboard_command;
pub mod delivery;
pub mod desk;
mod device_catalog;
pub mod device_command;
pub mod diagnostics;
mod disk;
mod display_text;
pub mod domain;
pub mod engine;
mod environment;
mod fetch;
mod files;
pub use files::{FileRoots, inode_text};
pub use fork::AGENT_NAME_LIMIT;
pub use input_queue::{FILES_FULL as QUEUE_FILES_FULL, FULL as QUEUE_FULL, InterruptStep};
mod agent_groups;
mod agent_layout;
pub mod find;
pub mod fixture;
mod fork;
mod github;
mod github_poll;
mod github_store;
mod gitlab;
pub mod global_instruction;
pub mod guest_panes;
mod handle;
pub mod herdr_import;
pub mod input_gate;
mod input_queue;
pub mod issues;
mod kit;
mod labels;
mod latest_file;
pub mod launch;
pub mod links;
pub mod live;
pub mod local_issues;
pub mod memory_command;
pub mod memory_hook;
mod memory_pressure;
pub mod minute;
pub mod mission_criteria;
pub mod mission_events;
pub mod mission_halt;
mod mission_health;
pub mod mission_issues;
mod mission_record;
pub mod mission_repos;
mod mission_store;
pub mod missions;
mod model;
pub mod node;
pub mod node_access;
pub mod node_migration;
pub mod notice_place;
mod observed;
pub mod operator_input;
pub mod pane_command;
mod pane_reopen;
pub mod peer_machines;
pub mod peer_work;
mod persistence;
pub mod plans;
mod ports;
pub mod product_analytics;
mod project_context;
pub mod project_open;
mod project_settings;
mod reader;
mod recent_closed;
pub mod recover;
pub mod remote;
mod request_view;
mod runtime;
pub mod schema;
mod session_archive;
mod session_excerpt;
pub mod session_names;
mod session_sync;
mod settings_copy;
mod sidebar;
mod split_tree;
mod start_claim;
mod start_prompt;
pub mod store_command;
#[cfg(test)]
mod stored_state_tests;
pub mod suggestions;
pub mod tasks;
mod terminal_attachments;
pub mod terminal_reports;
mod usage;
pub mod usage_ledger;
pub mod view_feedback;
mod view_layout;
mod wait_runner;
pub mod waits;
pub mod whose_work;
pub mod work_names;
mod workflow;
pub mod workspace;
pub mod workspace_control;
pub mod workspace_views;
pub(crate) mod worktree_cleanup;
pub mod worktree_command;
mod worktree_control;
mod worktrees;
mod zoneinfo;

pub use handle::{
    Core, DESK_ASK_SAVED_WITHIN, DeskThreadAnswer, ExecAsk, PreparedChanges, PreparedPrFile,
};
pub use model::ThreadSession;
pub use model::{
    ChangedFileStatus, CopiedDefinitionSnapshot, LookChange, LookChanges, LookView, LookViews,
    PaneConversation, RemoteFileListSnapshot, RemoteSessionSnapshot, RemoteStatusSnapshot,
    RestPatch, RestSections, RightPanelSection, SnapshotDeltaWire, ThreadInputState,
    rest_patch_step,
};
pub use model::{
    CoreOptions, DeviceHostState, DeviceProblem, DeviceRegistration, HerdrImportSnapshot,
    InterfaceLanguage, LinkOrigin, SCHEMA_VERSION, SaveImportKind, SaveImportStage, Snapshot,
    SnapshotDeltaPayload,
};
pub use model::{
    DESK_ASK_OPTIONS_MAX, DESK_CONNECTION_IN_FLIGHT, DESK_THREAD_LIST_MAX, DESK_WAIT_MS,
    DeskAttachment, DeskCallerConversation, DeskMention, DeskPicked, DeskReplyFile, DeskThreadCall,
    DeskThreadCommand, DeskThreadOpener, DeskThreadSend, DeskThreadsSearch, DeskWaitEnd,
    ScreenAnswer, ScreenAsk, ScreenConfirm,
};
pub use persistence::dialing_nodes;
pub use runtime::AskedCall;
pub use runtime::WorkspaceRemoteRoute;
pub use runtime::device_switch::{DeviceSwitchSource, SWITCHED_PROJECTS, SwitchVia};
pub use runtime::look::LookScreen;
pub use runtime::mission_stills::{
    StillAsk, StillOwner, StillView, StillWork, valid_name as valid_still_name,
};
pub use runtime::serialize_snapshot_delta;
pub use runtime::thread_page_parts;
pub use runtime::{FoundWords, RecordHit, RecordUnread, find_in_record};
pub use view_layout::{DisplayKind, ExternalFile, page_of_file};

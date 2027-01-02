//! Who may send each kind of client event (PRD D-53, D-67).
//!
//! Every event kind a screen can send is in [`CLASSES`] with its class, and
//! a connection is a [`Client`] of one kind. An event goes on only when its
//! class admits the connection's kind; any other, and a kind the table does
//! not hold, is answered on that connection alone with a [`refusal`] frame
//! the page ignores, and logged. A refused event never reaches the core, so
//! it never lands in the `status.last_error` every screen shows.
//!
//! The table is the one judgment: `server.rs` routes an admitted event to
//! its handler and no longer asks who sent it. The test at the bottom fails
//! when the core decodes a kind the table does not hold.

use axum::extract::ws::Message;
use serde_json::json;

/// What kind of connection sent an event.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Client {
    /// A window: the desktop app's or a browser tab of this machine, or a
    /// linked node's window the old node role relays here (release B
    /// removes that path, PRD D-42).
    Window { desktop: bool },
    /// Another machine's view of this core, over a peer connection's screen
    /// stream (D-53).
    Remote,
    /// A client with this machine's token that draws no screen.
    Tool,
}

impl Client {
    /// Where a choice of the operator's look this connection sends is made
    /// (`docs/status-model.md`, Hide owns the read axis): a window of this
    /// machine chooses here; another machine's view, `viewer` by its key,
    /// chooses in that view, which counts only while that machine shows it;
    /// and a tool chooses nowhere, so what it moves stays where the operator
    /// last chose. A focus an agent's command on this machine sends after the
    /// operator chose in a view, and left it, so never makes that choice
    /// count again.
    pub(crate) fn look_screen(self, viewer: Option<String>) -> Option<hide_core::LookScreen> {
        match self {
            Self::Window { .. } => Some(hide_core::LookScreen::Own),
            Self::Remote => viewer.map(hide_core::LookScreen::View),
            Self::Tool => None,
        }
    }
}

/// Which connections may send a kind.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Class {
    /// Any screen of this core, another machine's view of it included.
    Screen,
    /// A window a person looks at, here or on another machine.
    Window,
    /// A window of this machine only: approving what reaches this machine
    /// (pairing, external tools), which machine's screen it shows and its
    /// own counts.
    OwnWindow,
    /// This machine's desktop window only: its notifications.
    Desktop,
    /// A client of this machine, never another machine's view of it: what
    /// changes this machine's devices or reaches past Hide (an outside app,
    /// Finder).
    Local,
    /// Sent by the daemon itself; never a client's.
    Daemon,
}

impl Class {
    pub(crate) fn admits(self, client: Client) -> bool {
        match self {
            Self::Screen => true,
            Self::Window => matches!(client, Client::Window { .. } | Client::Remote),
            Self::OwnWindow => matches!(client, Client::Window { .. }),
            Self::Desktop => client == Client::Window { desktop: true },
            Self::Local => matches!(client, Client::Window { .. } | Client::Tool),
            Self::Daemon => false,
        }
    }
}

/// Families a handler reads by their prefix; a kind in [`CLASSES`] wins
/// over its family.
const FAMILIES: &[(&str, Class)] = &[
    // The pairing of machines: share, allow, pause, remove and the request
    // the other way (D-53, B52).
    ("pairing_", Class::OwnWindow),
    // This machine's phones: turning them on, their way, the QR, renaming
    // and removing one, from any window, a paired machine's view of this
    // one included, since its grant is already the owner's whole account
    // (D-70, D-76).
    ("mobile_", Class::Window),
];

/// The class of `kind`, or `None` for a kind no one classified.
pub(crate) fn class_of(kind: &str) -> Option<Class> {
    CLASSES
        .binary_search_by(|(listed, _)| listed.cmp(&kind))
        .ok()
        .map(|at| CLASSES[at].1)
        .or_else(|| {
            FAMILIES
                .iter()
                .find(|(prefix, _)| kind.starts_with(prefix))
                .map(|(_, class)| *class)
        })
}

/// Why an event was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Refused {
    /// No class names the kind.
    Unclassified,
    /// The kind's class does not admit this connection.
    NotHere,
}

impl Refused {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Unclassified => "unclassified",
            Self::NotHere => "not_here",
        }
    }
}

/// Whether `client` may send `kind`.
pub(crate) fn admit(kind: &str, client: Client) -> Result<(), Refused> {
    match class_of(kind) {
        None => Err(Refused::Unclassified),
        Some(class) if class.admits(client) => Ok(()),
        Some(_) => Err(Refused::NotHere),
    }
}

/// The answer to a refused event: for that connection alone, and ignored by
/// the page, which never sends a kind it is not shown (B52).
pub(crate) fn refusal(kind: &str, reason: Refused) -> Message {
    Message::Text(
        json!({"type": "refused", "payload": {"kind": kind, "reason": reason.name()}})
            .to_string()
            .into(),
    )
}

/// Logs a refusal with the kind and the connection, never the payload.
pub(crate) fn log_refusal(kind: &str, reason: Refused, client: Client, connection: u64) {
    hide_core::diagnostic!(json!({
        "component": "hided", "kind": "event.refused",
        "event": kind.chars().take(64).collect::<String>(), "reason": reason.name(),
        "client": format!("{client:?}"), "connection": connection,
    }));
}

use Class::{Daemon, Desktop, Local, OwnWindow, Screen, Window};

/// Every kind a screen sends, sorted, with its class: the core's kinds and
/// the ones hided answers itself.
pub(crate) const CLASSES: &[(&str, Class)] = &[
    ("access_call", OwnWindow),
    ("access_invite_cancel", OwnWindow),
    ("access_revoke", OwnWindow),
    ("add_project_folder_set", Screen),
    ("agent_account_sign_in", Screen),
    ("agent_added_test", Screen),
    ("agent_continue", Screen),
    ("agent_definition_remove", Screen),
    ("agent_definition_restore", Screen),
    ("agent_definitions_read", Screen),
    ("agent_group", Screen),
    ("agent_layout", Screen),
    ("agent_logo_mode_set", Screen),
    ("agent_onboarding_apply", Screen),
    ("agent_permission_set", Screen),
    ("agent_profile_change", Screen),
    ("agent_sleep", Screen),
    ("agent_sleep_set", Screen),
    ("agent_start_in_checkout", Screen),
    ("agent_tree_toggle", Screen),
    ("agent_wake", Screen),
    ("ai_settings", Screen),
    ("archive_check", Screen),
    ("archive_delete", Screen),
    ("archive_open", Screen),
    ("archive_resume", Screen),
    ("archive_session", Screen),
    ("ask_context_read", Screen),
    ("attachment_cancel", Screen),
    ("attachment_commit", Screen),
    ("attachment_stage", Screen),
    ("auto_switch_set", Screen),
    ("automation_add", Screen),
    ("automation_call", Screen),
    ("automation_edit", Screen),
    ("automation_look_seen", Screen),
    ("automation_pause", Screen),
    ("automation_remove", Screen),
    ("automation_resume", Screen),
    ("automation_run", Screen),
    ("automation_run_open", Screen),
    ("automation_run_result_open", Screen),
    ("automation_run_stop", Screen),
    ("automation_run_viewing", Screen),
    ("automation_seen", Screen),
    ("backlog_add", Screen),
    ("backlog_dismiss", Screen),
    ("backlog_origin", Screen),
    ("backlog_origin_close", Screen),
    ("backlog_retry", Screen),
    ("backlog_undo", Screen),
    ("browser_comment", OwnWindow),
    ("browser_open", Screen),
    ("browser_state", Screen),
    ("cancel_repository_clone", Screen),
    ("card_refresh", Screen),
    ("changes_select", Screen),
    ("check_close_status", Screen),
    ("check_sleeping_session", Screen),
    ("checkout_agents_toggle", Screen),
    ("checkout_catch_up", Screen),
    ("cleanup_confirm", Screen),
    ("cleanup_dismiss", Screen),
    ("cleanup_review", Screen),
    ("click", Screen),
    ("clone_repository", Screen),
    ("clone_target", Screen),
    ("close_pane", Screen),
    ("close_tab", Screen),
    ("close_tree", Screen),
    ("close_workspace", Screen),
    ("codex_daemon_disable", Screen),
    ("color_theme_set", Screen),
    // Whether someone sits here, summed over the desktop hosts' reports.
    ("computer_use", Daemon),
    ("conductor_settings_set", Screen),
    ("create_pane", Screen),
    ("create_tab", Screen),
    ("create_workspace", Screen),
    ("create_worktree", Screen),
    ("deliver_letters_now", Screen),
    // An approval card is the operator's alone (PRD external-connections
    // D-28): a window answers it, never a tool.
    ("desk_approval", Window),
    ("desk_ask_fold", Screen),
    ("desk_commands_check", Screen),
    ("desk_front", Screen),
    ("desk_install", Screen),
    ("desk_job_cancel", Screen),
    ("desk_job_read", Screen),
    ("desk_job_requeue", Screen),
    ("desk_lane", Screen),
    ("desk_models", Screen),
    ("desk_output_seen", Screen),
    ("desk_queued_clear", Screen),
    ("desk_queued_remove", Screen),
    ("desk_queued_restore", Screen),
    ("desk_queued_resume", Screen),
    ("desk_queued_send", Screen),
    ("desk_restart", Screen),
    ("desk_select", Screen),
    ("desk_settings_set", Screen),
    ("desk_thread_call", Screen),
    ("desk_thread_seen", Screen),
    ("desk_typing", Screen),
    ("desk_view_open", Screen),
    ("desktop_activity", Desktop),
    ("desktop_notices", Desktop),
    ("desktop_notifications_set", OwnWindow),
    ("detail_open", Screen),
    ("device_host_consent", Local),
    ("device_host_retry", Local),
    ("device_sign_in", Local),
    ("device_switch", Daemon),
    ("dir_create", Screen),
    ("disk_watch", Screen),
    ("dismiss_agent_close", Screen),
    ("editor_text_scale", Screen),
    ("external_forgotten", Local),
    ("external_grants", Local),
    ("external_open", Local),
    ("fetch_look", Screen),
    ("file_bytes", Screen),
    ("file_close", Screen),
    ("file_conflict", Screen),
    ("file_create", Screen),
    ("file_draft", Screen),
    ("file_focus", Screen),
    ("file_index", Screen),
    ("file_index_all", Screen),
    ("file_keep_open", Screen),
    ("file_list", Screen),
    ("file_open", Screen),
    ("file_save", Screen),
    ("file_view", Screen),
    ("first_run_advance", Screen),
    ("first_run_back", Screen),
    ("first_run_draft", Screen),
    ("first_run_sign_in_withdraw", Screen),
    ("focus_checkout", Screen),
    ("focus_device", Screen),
    ("focus_pane", Screen),
    ("focus_tab", Screen),
    ("fork_pane", Screen),
    ("git_worktree_open", Screen),
    ("git_worktree_set_base", Screen),
    ("github_request", Screen),
    ("github_search", Screen),
    // A guest's pane here is ended from a window that may already type into
    // it: this machine's, or the screen another machine shows of it, which
    // only a machine holding an open grant to this one draws (D-74, B10).
    ("guest_pane_close", Window),
    ("guest_panes", Daemon),
    ("guest_work_fold_toggle", Screen),
    ("herdr_import", Screen),
    ("herdr_profiles_list", Screen),
    ("hide_ai_switch", Screen),
    ("hide_ai_wake", Daemon),
    ("home_folder_list", Screen),
    ("human_turn_done", Screen),
    ("importable_projects", Screen),
    ("inactive_checkouts_toggle", Screen),
    ("inactive_projects_toggle", Screen),
    ("input_queue_clear", Screen),
    ("input_queue_remove", Screen),
    ("input_queue_restore", Screen),
    ("input_queue_resume", Screen),
    ("input_queue_send", Screen),
    ("interface_language_set", Screen),
    ("issue_detail_request", Screen),
    ("issue_set_open", Screen),
    ("issue_settings_set", Screen),
    ("issue_source_set", Screen),
    ("key", Screen),
    ("kit_agent_set", Screen),
    ("kit_check", Screen),
    ("kit_reinstall", Screen),
    ("kit_store", Screen),
    ("link_open_set", Screen),
    ("links_close", Screen),
    ("links_open", Screen),
    ("local_issue_update", Screen),
    ("machine_profile_connect", Local),
    ("machine_profiles_list", Local),
    ("memory_action", Screen),
    ("memory_evictions_seen", Screen),
    ("memory_expand", Screen),
    ("memory_open", Screen),
    ("memory_search", Screen),
    ("migrate_main_branch", Screen),
    // What only the operator answers (a decision, a gate, 끝으로, a warning
    // only they release) comes from a window a person looks at, never from a
    // tool with this machine's token (PRD bot-thread-conductor D-09, B22).
    ("mission_answer", Window),
    ("mission_attention", Window),
    ("mission_brief_read", Screen),
    ("mission_end", Window),
    // A stop and what ends it are the operator's alone, so no agent undoes
    // one.
    ("mission_go_on", Window),
    ("mission_halt", Window),
    // Who conducts next is the operator's choice (PRD mission-node-simple
    // B15): a window makes the handover, never a tool.
    ("mission_handover", Window),
    ("mission_material", Screen),
    ("mission_put_away", Screen),
    ("mission_rename", Screen),
    ("mission_reopen", Screen),
    ("mission_shown", Screen),
    ("mission_view_reopen", Screen),
    ("open_external", Local),
    ("overview_graph_change", Screen),
    ("overview_open_result", Screen),
    ("overview_open_section", Screen),
    ("overview_refresh", Screen),
    // How this machine's own Hide takes an update (with-hide/hide#3786).
    ("own_updates", Daemon),
    ("pair_view", Screen),
    ("pair_view_desk", Screen),
    // Where the desktop app's own updates stand, which only it knows: what
    // this machine tells a machine that may update it (with-hide/hide#3786).
    ("pairing_app_update", Desktop),
    // This machine's own choice to keep itself matched, which a paired
    // machine's view of it may change, as a machine that holds a grant here
    // may over the connection (with-hide/hide#3786).
    ("pairing_auto_match_here", Window),
    // A window's answer to an agent's ask, as a phone's (PRD desk-2-ui B14).
    ("pane_ask", Screen),
    ("pane_choice", Screen),
    ("pane_find", Screen),
    ("pane_find_open", Screen),
    ("pane_input_sent", Daemon),
    ("pane_input_submitted", Daemon),
    ("pane_input_unsent", Daemon),
    ("pane_move", Screen),
    ("pane_move_check", Screen),
    ("pane_move_preview", Screen),
    ("pane_move_preview_cancel", Screen),
    ("pane_reopen", Screen),
    ("pane_text_scale", Screen),
    ("pane_turn_row_mode_set", Screen),
    ("pane_viewing", Screen),
    ("path_copy", Screen),
    ("path_import", Screen),
    ("path_move", Screen),
    ("path_rename", Screen),
    ("path_trash", Screen),
    ("peer_machines", Daemon),
    // What another machine told of its own work (D-50).
    ("peer_work", Daemon),
    ("phone_viewing", Daemon),
    ("place_visit", Screen),
    ("pr_card_read", Screen),
    ("pr_delegate", Screen),
    ("pr_feedback_read", Screen),
    ("pr_link_issue", Screen),
    ("pr_merge", Screen),
    ("pr_open", Screen),
    ("pr_update_branch", Screen),
    ("practice_invite_close", Screen),
    ("practice_progress_set", Screen),
    ("product_analytics_connected", OwnWindow),
    ("product_analytics_set", Screen),
    ("project_checkouts_fold", Screen),
    ("project_memory_navigate", Screen),
    ("project_settings_set", Screen),
    ("project_target", Screen),
    ("rail_counts_set", Screen),
    ("reconnect_pane", Screen),
    ("refresh_status", Screen),
    ("register_device", Local),
    ("remote_control", Local),
    ("remote_file_list", Screen),
    // Which machines show their view of this one now (`remote_screen`).
    ("remote_views", Daemon),
    ("remove_device", Local),
    ("remove_workspace", Screen),
    ("remove_worktree", Screen),
    ("rename_device", Local),
    ("rename_tab", Screen),
    ("reopen_closed", Screen),
    ("reorder_tab", Screen),
    ("request_view", Screen),
    ("resize_pane", Screen),
    ("resolve_session", Screen),
    ("retry_agent_close", Screen),
    ("retry_connect", Screen),
    ("reveal_path", Local),
    ("revisit_done", Screen),
    ("revisit_star", Screen),
    ("screen_intro_seen", Screen),
    ("session_asks_answer", Screen),
    ("session_asks_take_back", Screen),
    ("session_fold_toggle", Screen),
    ("session_missed_status", Screen),
    ("session_pin_set", Screen),
    ("session_read", Screen),
    ("session_record_close", Screen),
    ("session_record_open", Screen),
    // A person names a session (`hide_core::session_names`), as `rename_tab` names a tab.
    ("session_rename", Screen),
    ("session_snapshot", Screen),
    ("session_thread_close", Screen),
    ("session_thread_find", Screen),
    ("session_thread_input", Screen),
    ("session_thread_interrupt", Screen),
    ("session_thread_latest", Screen),
    ("session_thread_newer", Screen),
    ("session_thread_older", Screen),
    ("session_thread_open", Screen),
    ("session_thread_switch", Screen),
    ("session_tree_toggle", Screen),
    ("session_work_search", Screen),
    ("sessions_refresh", Screen),
    ("sessions_set_filter", Screen),
    ("set_checkout_issue", Screen),
    ("set_checkout_purpose", Screen),
    ("set_primary_checkout", Screen),
    ("settings_copy_apply", Window),
    ("settings_copy_ask", Window),
    ("sidebar_lens_set", Screen),
    ("sidebar_project_set", Screen),
    ("sidebar_sections_set", Screen),
    ("ssh_hosts_list", Local),
    ("start_words", Screen),
    ("store_ask_answer", Screen),
    ("stray_dismiss", Screen),
    ("stray_hand_off", Screen),
    ("stray_restore", Screen),
    ("suggestion_action", Screen),
    ("suggestion_branch_file", Screen),
    ("suggestion_evidence", Screen),
    ("suggestion_settings", Screen),
    ("suggestions_intro_seen", Screen),
    ("task_agent_retry", Screen),
    ("task_board_set", Screen),
    ("task_operation_ack", Screen),
    ("task_pr_only_set", Screen),
    ("task_reveal", Local),
    ("task_view_set", Screen),
    ("terminal_attachment", Screen),
    ("terminal_attachment_action", Screen),
    ("terminal_attachment_ready", Screen),
    ("terminal_mouse", Screen),
    ("terminal_resize", Screen),
    ("terminal_scroll", Screen),
    ("terminal_viewport", Screen),
    ("test_device", Local),
    ("theme_set", Screen),
    ("thread_input", Screen),
    ("todo_start", Screen),
    ("todo_take_back", Screen),
    ("todo_tell", Screen),
    ("toggle_conversation", Screen),
    ("toggle_zoom", Screen),
    ("turn_answer_read", Screen),
    ("ui_attached", Daemon),
    ("ui_state_update", Screen),
    ("usage_hidden_set", Screen),
    ("usage_pin_set", Screen),
    ("view_comment", Window),
    ("view_feedback_send", Window),
    ("view_layout", Screen),
    ("view_show_as", Screen),
    // Dictation runs on the machine whose window has the microphone: a
    // view of this machine from another is served by that machine's own
    // daemon (`voice`).
    ("voice_cancel", OwnWindow),
    ("voice_model_download", OwnWindow),
    ("voice_model_download_cancel", OwnWindow),
    ("voice_model_read", OwnWindow),
    ("voice_model_warm", OwnWindow),
    ("voice_start", OwnWindow),
    ("voice_stop", OwnWindow),
    ("wake_sleeping_session", Screen),
    // Whether a window holds the keyboard, and what it draws: a window of
    // this machine's for this machine's windows, another machine's view for
    // that view alone, never for this machine's windows (`remote_screen`,
    // `docs/adr/0063-a-paired-view-is-the-operator.md`).
    ("window_focus", Window),
    ("window_screen", OwnWindow),
    // Which Hide Bot thread a window or a view shows: the daemon keeps each
    // connection's own and ends it with the connection.
    ("window_thread", Window),
    ("workspace_pin_set", Screen),
    ("workspace_view", Screen),
    ("worktree_name_suggest", Screen),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The kinds the core decodes, read from its decoder: the arms of
    /// `validate_event`'s match and the kinds of the families it hands on.
    fn core_kinds() -> BTreeSet<String> {
        let read = |file: &str| {
            let path = format!(
                "{}/../hide-core/src/runtime/{file}",
                env!("CARGO_MANIFEST_DIR")
            );
            std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
        };
        let literals = |text: &str| -> Vec<String> {
            text.split('"')
                .skip(1)
                .step_by(2)
                .map(str::to_owned)
                .collect()
        };
        let events = read("events.rs");
        let start = events
            .find("fn validate_event")
            .and_then(|at| {
                events[at..]
                    .find("match kind.as_str() {")
                    .map(|found| at + found)
            })
            .expect("validate_event matches on the kind");
        let end = start
            + events[start..]
                .find("_ => Err(EventValidationError")
                .expect("validate_event ends with the unknown kind");
        let mut kinds = BTreeSet::new();
        for line in events[start..end].lines() {
            let arm = line.trim_start();
            if arm.starts_with('"')
                && let Some((head, _)) = arm.split_once("=>")
            {
                kinds.extend(literals(head));
            }
        }
        for (file, list) in [
            ("automations.rs", "EVENT_KINDS: [&str;"),
            ("access.rs", "KINDS: [&'static str;"),
            ("desk.rs", "KINDS: [&'static str;"),
        ] {
            let text = read(file);
            let at = text
                .find(list)
                .unwrap_or_else(|| panic!("{file} lists its kinds"));
            let body = &text[at..];
            let body = &body[body.find("= [").unwrap()..body.find("];").unwrap()];
            kinds.extend(literals(body));
        }
        assert!(kinds.len() > 200, "the decoder was not read: {kinds:?}");
        kinds
    }

    /// The kinds the daemon answers before the core sees them: each one an
    /// arm of `handle_client_text` names (`Some("…")`), its device file
    /// events and the automation screen's kind.
    fn daemon_kinds() -> BTreeSet<String> {
        let path = format!("{}/src/server.rs", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
        let start = text
            .find("fn handle_client_text(")
            .expect("the daemon reads a screen's events in handle_client_text");
        let end = start
            + text[start..]
                .find("\n}\n")
                .expect("handle_client_text ends");
        let mut kinds = BTreeSet::new();
        for arm in text[start..end].split("Some(").skip(1) {
            let Some(close) = arm.find(')') else {
                continue;
            };
            kinds.extend(
                arm[..close]
                    .split('"')
                    .skip(1)
                    .step_by(2)
                    .map(str::to_owned),
            );
        }
        kinds.extend(
            crate::server::DEVICE_FILE_EVENTS
                .iter()
                .map(|kind| (*kind).to_owned()),
        );
        kinds.insert(crate::automation_screen::KIND.to_owned());
        kinds.extend(crate::voice::KINDS.iter().map(|kind| (*kind).to_owned()));
        assert!(
            kinds.len() > 20,
            "handle_client_text was not read: {kinds:?}"
        );
        kinds
    }

    #[test]
    fn every_kind_the_core_or_the_daemon_reads_has_a_class() {
        let unclassified: Vec<_> = core_kinds()
            .into_iter()
            .chain(daemon_kinds())
            .filter(|kind| class_of(kind).is_none())
            .collect();
        assert!(
            unclassified.is_empty(),
            "add each to CLASSES with the class that may send it (PRD D-67): {unclassified:?}"
        );
    }

    #[test]
    fn the_table_is_sorted_and_names_each_kind_once() {
        for pair in CLASSES.windows(2) {
            assert!(pair[0].0 < pair[1].0, "{} then {}", pair[0].0, pair[1].0);
        }
    }

    /// PRD bot-thread-conductor D-09, B22: the operator's answer to a
    /// decision or a gate, their `끝으로` and a warning only they release,
    /// like their handover of a Conductor and an approval card, come from a
    /// window, here or another machine's view of this one, never from a tool
    /// that draws no screen.
    #[test]
    fn only_a_window_answers_for_the_operator() {
        for kind in [
            "mission_answer",
            "mission_attention",
            "mission_end",
            "mission_go_on",
            "mission_halt",
            "mission_handover",
            "desk_approval",
        ] {
            assert_eq!(
                admit(kind, Client::Window { desktop: false }),
                Ok(()),
                "{kind}"
            );
            assert_eq!(admit(kind, Client::Remote), Ok(()), "{kind}");
            assert_eq!(admit(kind, Client::Tool), Err(Refused::NotHere), "{kind}");
        }
    }

    /// Another machine's view of this one shows the work and refuses what
    /// lets a machine or a tool in, what moves past Hide, and what counts as
    /// someone in front of this machine or as its windows (D-53, D-67, B52).
    #[test]
    fn a_remote_screen_works_but_lets_nothing_in() {
        for kind in [
            "key",
            "terminal_viewport",
            "rename_tab",
            "file_bytes",
            "ui_state_update",
            // A screen that types into another machine's pane here may end
            // it (D-74); it gives that screen nothing it could not do.
            "guest_pane_close",
            // The view's own keyboard, which is that view's and never this
            // machine's windows' (`remote_screen`, ADR 0063).
            "window_focus",
            // This machine's own choice to keep itself matched, which the
            // machine that opens it may change from its view of it.
            "pairing_auto_match_here",
        ] {
            assert_eq!(admit(kind, Client::Remote), Ok(()), "{kind}");
        }
        for kind in [
            "pairing_share",
            "pairing_answer",
            "pairing_pause",
            "pairing_remove",
            "pairing_request",
            "access_revoke",
            "access_call",
            "access_invite_cancel",
            "register_device",
            "remove_device",
            "rename_device",
            "pairing_rename",
            // Asking a third machine, as this one's operator, stays this
            // machine's own windows'.
            "pairing_auto_match",
            "remote_control",
            "open_external",
            "reveal_path",
            "window_screen",
            "product_analytics_connected",
            "desktop_activity",
        ] {
            assert_eq!(admit(kind, Client::Remote), Err(Refused::NotHere), "{kind}");
            assert_eq!(
                admit(kind, Client::Window { desktop: true }),
                Ok(()),
                "{kind}"
            );
        }
        // This machine's phones are paired, renamed and removed from any
        // window, a paired machine's view and a linked node's relayed screen
        // (a `Window` here) included (D-70, D-76).
        for kind in [
            "mobile_observe",
            "mobile_show_code",
            "mobile_hide_code",
            "mobile_rename",
            "mobile_revoke",
            "mobile_retry",
            "mobile_push_mode",
        ] {
            assert_eq!(
                admit(kind, Client::Window { desktop: false }),
                Ok(()),
                "{kind}"
            );
            assert_eq!(admit(kind, Client::Remote), Ok(()), "{kind}");
            assert_eq!(admit(kind, Client::Tool), Err(Refused::NotHere), "{kind}");
        }
        assert_eq!(
            admit("s3_unclassified_probe", Client::Remote),
            Err(Refused::Unclassified)
        );
        assert_eq!(
            admit("s3_unclassified_probe", Client::Window { desktop: true }),
            Err(Refused::Unclassified)
        );
    }

    #[test]
    fn a_window_chooses_here_a_view_in_its_machine_s_view_and_a_tool_nowhere() {
        let key = "ab".repeat(32);
        assert_eq!(
            Client::Window { desktop: true }.look_screen(None),
            Some(hide_core::LookScreen::Own)
        );
        assert_eq!(
            Client::Window { desktop: false }.look_screen(None),
            Some(hide_core::LookScreen::Own)
        );
        assert_eq!(
            Client::Remote.look_screen(Some(key.clone())),
            Some(hide_core::LookScreen::View(key))
        );
        assert_eq!(Client::Tool.look_screen(None), None);
    }

    #[test]
    fn what_the_daemon_sends_no_client_may() {
        for client in [
            Client::Window { desktop: true },
            Client::Remote,
            Client::Tool,
        ] {
            for kind in [
                "ui_attached",
                "peer_machines",
                "own_updates",
                "device_switch",
                "guest_panes",
                "peer_work",
                // A view never says which machines show this one: a page
                // that did could keep its own look counting after it closed.
                "remote_views",
                // Whether someone sits here is the desktop host's report,
                // summed by the daemon.
                "computer_use",
            ] {
                assert_eq!(admit(kind, client), Err(Refused::NotHere), "{kind}");
            }
        }
        assert_eq!(
            admit("desktop_notices", Client::Window { desktop: false }),
            Err(Refused::NotHere)
        );
        // Only this machine's desktop app knows how it updates: a browser
        // tab, another machine's view and a tool cannot say it for it.
        for client in [
            Client::Window { desktop: false },
            Client::Remote,
            Client::Tool,
        ] {
            assert_eq!(
                admit("pairing_app_update", client),
                Err(Refused::NotHere),
                "{client:?}"
            );
        }
        assert_eq!(
            admit("pairing_app_update", Client::Window { desktop: true }),
            Ok(())
        );
        assert_eq!(admit("window_focus", Client::Tool), Err(Refused::NotHere));
        assert_eq!(admit("window_screen", Client::Tool), Err(Refused::NotHere));
    }
}

use std::sync::Arc;

use super::*;

/// Turns a taken delta into the bytes the shell reads.
///
/// It takes the payload and nothing else. That signature is the guarantee the
/// runtime mutex is not held here: there is no runtime in scope to lock. The
/// caller takes a payload under the lock, drops the guard, and calls this.
pub fn serialize_snapshot_delta(
    payload: &crate::model::SnapshotDeltaPayload,
) -> Result<Vec<u8>, serde_json::Error> {
    serde_json::to_vec(&crate::model::SnapshotDeltaWire::borrow(payload))
}

/// Revision bookkeeping for the delta snapshot wire. Revisions are stamped
/// lazily at read time. The rest and editor sections are compared against
/// the last stamped copy; the changes section and each View document carry
/// an edit number ([`crate::model::Edited`]) taken wherever they may change,
/// so a read compares two numbers instead of several diffs or a whole file.
/// A change between reads always leaves a number the stamp does not hold,
/// so it is never swallowed.
#[derive(Default)]
pub(super) struct DeltaState {
    revision: u64,
    rest_revision: u64,
    usage_revision: u64,
    usage_edit: u64,
    last_usage: Option<Arc<crate::usage::model::UsageSnapshot>>,
    editor_revision: u64,
    changes_revision: u64,
    memory_revision: u64,
    /// `None` until Memory has a Project open or a pane's received cards; the
    /// section is never unset after that.
    last_memory: Option<Arc<crate::model::MemorySnapshot>>,
    suggestions_revision: u64,
    /// `None` until the Hide AI tool opens a Project.
    last_suggestions: Option<Arc<crate::model::SuggestionsSnapshot>>,
    desk_revision: u64,
    /// `None` until Desk is installed.
    last_desk: Option<Arc<crate::model::DeskSnapshot>>,
    desk_live_revision: u64,
    last_desk_live: Option<Arc<crate::model::DeskLiveSnapshot>>,
    desk_jobs_revision: u64,
    last_desk_jobs: Option<Arc<crate::model::DeskJobsSnapshot>>,
    desk_mentions_revision: u64,
    last_desk_mentions: Option<Arc<crate::model::DeskMentionsSnapshot>>,
    desk_threads_revision: u64,
    last_desk_threads: Option<Arc<crate::model::DeskThreadsSection>>,
    session_cards_revision: u64,
    last_session_cards: Option<Arc<crate::model::SessionCardsSnapshot>>,
    desk_commands_revision: u64,
    last_desk_commands: Option<Arc<crate::model::DeskCommandsSnapshot>>,
    access_revision: u64,
    last_access: Option<Arc<crate::model::AccessSnapshot>>,
    automations_revision: u64,
    /// `None` until the core restored its automations.
    last_automations: Option<Arc<crate::automations::AutomationsSnapshot>>,
    link_summaries_revision: u64,
    last_link_summaries: Option<Arc<crate::links::LinkSummariesSnapshot>>,
    link_panel_revision: u64,
    last_link_panel: Option<Arc<crate::links::LinkPanelSnapshot>>,
    session_record_revision: u64,
    last_session_record: Option<Arc<crate::links::ledger::SessionRecordSnapshot>>,
    session_work_search_revision: u64,
    last_session_work_search: Option<Arc<crate::links::ledger::SessionSearchSnapshot>>,
    session_thread_revision: u64,
    last_session_thread: Option<Arc<crate::model::SessionThreadSnapshot>>,
    session_thread_history_revision: u64,
    last_session_thread_history: Option<Arc<crate::model::SessionThreadHistorySnapshot>>,
    session_thread_find_revision: u64,
    last_session_thread_find: Option<Arc<crate::model::SessionThreadFindSnapshot>>,
    /// Reference-counted so a delta can carry the section out of the lock
    /// without copying it. The runtime never mutates one in place: a changed
    /// section becomes a new `Arc`, which leaves any payload already handed
    /// out holding the state it was taken at.
    last_rest: Option<Arc<crate::model::RestSections>>,
    last_editor: Option<Arc<crate::model::EditorSnapshot>>,
    last_changes: Option<Arc<crate::model::ChangesSnapshot>>,
    /// The edit number `last_changes` was copied at.
    last_changes_edit: u64,
    /// The View documents on screen, each stamped with its own revision
    /// (PRD S7 contract 3.1), so a keystroke re-sends only its document.
    /// Empty in a shell without View areas.
    documents: HashMap<String, StampedDocument>,
    documents_visible: Vec<String>,
    documents_visible_revision: u64,
}

struct StampedDocument {
    revision: u64,
    /// The edit number `document` was copied at.
    edit: u64,
    document: Arc<EditorDocumentSnapshot>,
}

impl Runtime {
    /// Takes one delta response for the snapshot wire: sections whose revision
    /// passed `have_revision`.
    /// Reading is idempotent - the same cursors return the same delta again -
    /// so a caller that failed to apply a response recovers by re-reading with
    /// its unadvanced cursor.
    ///
    /// This is the half that needs the runtime, and it is deliberately the
    /// only half: it stamps revisions and copies out what the wire needs, and
    /// `serialize_snapshot_delta` turns that into bytes with the lock already
    /// released. Serializing here would put the whole navigator, ui state and
    /// terminal output through `serde_json` while every attach thread and the
    /// shell's next read wait on the mutex.
    /// Lays each published agent and pane row's machine and own pane id, and
    /// each editor tab's machine,
    /// read from its pane id by the one address owner, so the shell reads
    /// them from the row and never splits an id. A row already carrying
    /// them is left as it is, so an unchanged section keeps its allocation.
    fn stamp_row_addresses(&mut self) {
        fn stamp(node: &str, id: &str, device_id: &mut String, device_pane_id: &mut String) {
            let (machine, own) = crate::address::split_pane(node, id);
            if device_id != machine {
                *device_id = machine.to_owned();
            }
            if device_pane_id != own {
                *device_pane_id = own.to_owned();
            }
        }
        fn stamp_workspaces(node: &str, workspaces: &mut [crate::model::WorkspaceSnapshot]) {
            for pane in workspaces
                .iter_mut()
                .flat_map(|workspace| workspace.checkouts.iter_mut())
                .flat_map(|checkout| checkout.tabs.iter_mut())
                .flat_map(|tab| tab.panes.iter_mut())
            {
                stamp(
                    node,
                    &pane.id,
                    &mut pane.device_id.0,
                    &mut pane.device_pane_id.0,
                );
            }
        }
        fn stamp_agents(node: &str, agents: &mut [crate::model::SidebarAgentSnapshot]) {
            for agent in agents {
                stamp(
                    node,
                    &agent.pane_id,
                    &mut agent.device_id.0,
                    &mut agent.device_pane_id.0,
                );
            }
        }
        let node = self.node.as_str().to_owned();
        stamp_agents(&node, &mut self.snapshot.navigator.agents);
        stamp_workspaces(&node, &mut self.snapshot.navigator.workspaces);
        for session in self
            .snapshot
            .status
            .remote
            .iter_mut()
            .filter_map(|remote| remote.session.as_mut())
        {
            stamp_agents(&node, &mut session.agents);
            stamp_workspaces(&node, &mut session.workspaces);
        }
        for tab in &mut self.snapshot.editor.tabs {
            let machine = crate::address::device_of(&tab.checkout_id).unwrap_or(&node);
            if tab.device_id.0 != machine {
                tab.device_id.0 = machine.to_owned();
            }
        }
    }

    /// The revisions, in the last published snapshot, of this machine's
    /// agent rows and of the devices' (whose rows ride their status): what
    /// a reader of the rows compares to know whether they moved since.
    pub(in crate::runtime) fn published_rows_revisions(&self) -> Option<(u64, u64)> {
        self.delta
            .last_rest
            .as_ref()
            .map(|rest| (rest.navigator.agents.revision, rest.status.remote.revision))
    }

    pub fn snapshot_delta_payload(
        &mut self,
        have_revision: u64,
    ) -> crate::model::SnapshotDeltaPayload {
        use crate::model::{RestSections, SnapshotDeltaPayload};

        // A run's tab is marked before the strip and the tree read it.
        self.mark_automation_run_tabs();
        // A front Workspace moved by the engine or by a device's own focus, not by
        // an event, is followed here, before anything is stamped.
        self.sync_workspace_view();
        // What a screen is about to be shown as the keyboard's pane is what
        // the nodes compare its next key with.
        self.sync_terminal_focus();
        // A plan's review moved by a command, the restore or a deleted
        // session is laid on the rows shown, before anything reads them.
        self.refresh_plan_reviews();
        // A mission's map follows its workers, its Conductor's pane and its
        // pull requests; the section is sent again only when it moved.
        self.refresh_missions();
        // The external tools' section counts the missions their agents
        // conduct, so it follows the book.
        self.refresh_access();
        // A mission a Hide Bot thread's session conducts asks as that
        // thread's line, so the threads read what the missions ask first.
        self.refresh_desk_mission_calls();
        // A mission no row carries is its device's own Needs You item, in
        // the same count as its agents (B14).
        self.publish_mission_asks();
        // An automation's runs follow their agents' panes; one that stopped
        // for a person is its own Needs You line (PRD automations D-12).
        self.refresh_automations();
        self.publish_automation_asks();
        // A Hide Bot thread that asks is its own Needs You line (D-29).
        self.publish_desk_asks();
        // A connection request is its own Needs You line until the operator
        // answers it (PRD external-connections B21).
        self.publish_connection_requests();
        // A bot's week counts its threads and replies, so it follows Desk's
        // threads section, not only the ledger's reports.
        self.refresh_bot_weeks();
        // The open mission's events, sent for that mission only.
        self.refresh_mission_events();
        // A pane's plan follows its session and the plan book.
        self.refresh_plans();
        // The 제안 tab follows Hide AI's readiness and GitHub's answer.
        self.refresh_suggestions();
        // A copy of another machine's settings forgets a machine that left
        // and reads what is left to do here; with no copy it reads nothing.
        self.refresh_settings_copy();
        // The pane floor's answers follow the layouts, the text scales and
        // the tabs on screen (`pane_floor`).
        self.refresh_pane_floor();
        // Every published row names its machine and its own pane id.
        self.stamp_row_addresses();
        // The one notice list, from the scopes and sections laid above.
        self.agent_scope_cache.notices.publish(&mut self.snapshot);
        self.note_snapshot_sent();
        if self.delta.usage_edit != self.usage_edit {
            self.delta.revision += 1;
            self.delta.usage_revision = self.delta.revision;
            self.delta.usage_edit = self.usage_edit;
            self.delta.last_usage = Some(Arc::new(self.snapshot.usage.clone()));
        }
        let rest = RestSections::capture(
            &self.snapshot,
            self.delta.last_rest.as_deref(),
            self.delta.revision + 1,
        );
        if rest.revision() > self.delta.rest_revision {
            self.delta.revision = rest.revision();
            self.delta.rest_revision = self.delta.revision;
            self.delta.last_rest = Some(Arc::new(rest));
            // A project removed, renamed or registered again rides `rest`
            // too: a thread row's and a bot's projects say it (`gone`).
            if self.desk_projects_moved() {
                self.compose_desk();
            }
            // Desk's cards read the rows, which ride `rest`: they are
            // followed only when it moved.
            self.refresh_desk_jobs();
            self.refresh_thread_cards(true);
        } else {
            // A conversation's cards also follow its pages.
            self.refresh_thread_cards(false);
        }
        if self.delta.last_editor.as_deref() != Some(&self.snapshot.editor) {
            self.delta.revision += 1;
            self.delta.editor_revision = self.delta.revision;
            self.delta.last_editor = Some(Arc::new(self.snapshot.editor.clone()));
        }
        let changes_edit = self.snapshot.changes.edit_number();
        if self.delta.last_changes.is_none() || self.delta.last_changes_edit != changes_edit {
            self.delta.revision += 1;
            self.delta.changes_revision = self.delta.revision;
            self.delta.last_changes = Some(Arc::new(crate::model::ChangesSnapshot::clone(
                &self.snapshot.changes,
            )));
            self.delta.last_changes_edit = changes_edit;
        }
        let views = self.separate_view_areas();
        if views {
            self.stamp_view_documents();
        }
        if let Some(memory) = &self.snapshot.memory
            && self.delta.last_memory.as_deref() != Some(memory)
        {
            self.delta.revision += 1;
            self.delta.memory_revision = self.delta.revision;
            self.delta.last_memory = Some(Arc::new(memory.clone()));
            // The 제안 tab's counts and its Memory rows follow the Memory
            // section, so it is composed again when that moved.
            self.compose_suggestions();
        }
        // Built off the lock as a new Arc whenever it changes, so identity
        // is the comparison.
        if let Some(suggestions) = &self.snapshot.suggestions
            && self
                .delta
                .last_suggestions
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, suggestions))
        {
            self.delta.revision += 1;
            self.delta.suggestions_revision = self.delta.revision;
            self.delta.last_suggestions = Some(Arc::clone(suggestions));
        }
        // Each Desk section is a new Arc whenever it changes.
        if let Some(desk) = &self.snapshot.desk
            && self
                .delta
                .last_desk
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, desk))
        {
            self.delta.revision += 1;
            self.delta.desk_revision = self.delta.revision;
            self.delta.last_desk = Some(Arc::clone(desk));
        }
        if let Some(live) = &self.snapshot.desk_live
            && self
                .delta
                .last_desk_live
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, live))
        {
            self.delta.revision += 1;
            self.delta.desk_live_revision = self.delta.revision;
            self.delta.last_desk_live = Some(Arc::clone(live));
        }
        if let Some(jobs) = &self.snapshot.desk_jobs
            && self
                .delta
                .last_desk_jobs
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, jobs))
        {
            self.delta.revision += 1;
            self.delta.desk_jobs_revision = self.delta.revision;
            self.delta.last_desk_jobs = Some(Arc::clone(jobs));
        }
        if let Some(cards) = &self.snapshot.session_cards
            && self
                .delta
                .last_session_cards
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, cards))
        {
            self.delta.revision += 1;
            self.delta.session_cards_revision = self.delta.revision;
            self.delta.last_session_cards = Some(Arc::clone(cards));
        }
        if let Some(mentions) = &self.snapshot.desk_mentions
            && self
                .delta
                .last_desk_mentions
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, mentions))
        {
            self.delta.revision += 1;
            self.delta.desk_mentions_revision = self.delta.revision;
            self.delta.last_desk_mentions = Some(Arc::clone(mentions));
        }
        if let Some(threads) = &self.snapshot.desk_threads
            && self
                .delta
                .last_desk_threads
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, threads))
        {
            self.delta.revision += 1;
            self.delta.desk_threads_revision = self.delta.revision;
            self.delta.last_desk_threads = Some(Arc::clone(threads));
        }
        if let Some(commands) = &self.snapshot.desk_commands
            && self
                .delta
                .last_desk_commands
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, commands))
        {
            self.delta.revision += 1;
            self.delta.desk_commands_revision = self.delta.revision;
            self.delta.last_desk_commands = Some(Arc::clone(commands));
        }
        if let Some(access) = &self.snapshot.access
            && self
                .delta
                .last_access
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, access))
        {
            self.delta.revision += 1;
            self.delta.access_revision = self.delta.revision;
            self.delta.last_access = Some(Arc::clone(access));
        }
        if let Some(automations) = &self.snapshot.automations
            && self
                .delta
                .last_automations
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, automations))
        {
            self.delta.revision += 1;
            self.delta.automations_revision = self.delta.revision;
            self.delta.last_automations = Some(Arc::clone(automations));
        }
        if let Some(summaries) = &self.snapshot.link_summaries
            && self.delta.last_link_summaries.as_deref() != Some(summaries)
        {
            self.delta.revision += 1;
            self.delta.link_summaries_revision = self.delta.revision;
            self.delta.last_link_summaries = Some(Arc::new(summaries.clone()));
        }
        if let Some(panel) = &self.snapshot.link_panel
            && self.delta.last_link_panel.as_deref() != Some(panel)
        {
            self.delta.revision += 1;
            self.delta.link_panel_revision = self.delta.revision;
            self.delta.last_link_panel = Some(Arc::new(panel.clone()));
        }
        // Worker answers are immutable Arcs; comparing identity costs no
        // request-body walk on a terminal notification.
        if let Some(record) = &self.snapshot.session_record
            && self
                .delta
                .last_session_record
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, record))
        {
            self.delta.revision += 1;
            self.delta.session_record_revision = self.delta.revision;
            self.delta.last_session_record = Some(Arc::clone(record));
        }
        if let Some(search) = &self.snapshot.session_work_search
            && self
                .delta
                .last_session_work_search
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, search))
        {
            self.delta.revision += 1;
            self.delta.session_work_search_revision = self.delta.revision;
            self.delta.last_session_work_search = Some(Arc::clone(search));
        }
        if let Some(thread) = &self.snapshot.session_thread
            && self
                .delta
                .last_session_thread
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, thread))
        {
            self.delta.revision += 1;
            self.delta.session_thread_revision = self.delta.revision;
            self.delta.last_session_thread = Some(Arc::clone(thread));
        }
        if let Some(history) = &self.snapshot.session_thread_history
            && self
                .delta
                .last_session_thread_history
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, history))
        {
            self.delta.revision += 1;
            self.delta.session_thread_history_revision = self.delta.revision;
            self.delta.last_session_thread_history = Some(Arc::clone(history));
        }
        if let Some(find) = &self.snapshot.session_thread_find
            && self
                .delta
                .last_session_thread_find
                .as_ref()
                .is_none_or(|last| !Arc::ptr_eq(last, find))
        {
            self.delta.revision += 1;
            self.delta.session_thread_find_revision = self.delta.revision;
            self.delta.last_session_thread_find = Some(Arc::clone(find));
        }
        // A cursor from the future has no valid meaning in-process; treat it
        // as a fresh reader so the response converges on full state.
        let have_revision = if have_revision > self.delta.revision {
            0
        } else {
            have_revision
        };

        SnapshotDeltaPayload {
            have_revision,
            current_rest: Arc::clone(self.delta.last_rest.as_ref().expect("rest is stamped")),
            schema_version: self.snapshot.schema_version,
            revision: self.delta.revision,
            usage: self
                .delta
                .last_usage
                .as_ref()
                .filter(|_| self.delta.usage_revision > have_revision)
                .map(Arc::clone),
            // The retained copies were compared against the live snapshot
            // above and rebuilt where they differed, so each is the live
            // section and costs a refcount instead of a copy. All three are
            // stamped by that block, so a missing one is a broken invariant
            // and not a section to send as null.
            rest: (self.delta.rest_revision > have_revision).then(|| {
                Arc::clone(
                    self.delta
                        .last_rest
                        .as_ref()
                        .expect("the rest section is stamped before a delta is taken"),
                )
            }),
            editor: (self.delta.editor_revision > have_revision).then(|| {
                Arc::clone(
                    self.delta
                        .last_editor
                        .as_ref()
                        .expect("the editor section is stamped before a delta is taken"),
                )
            }),
            changes: (self.delta.changes_revision > have_revision).then(|| {
                Arc::clone(
                    self.delta
                        .last_changes
                        .as_ref()
                        .expect("the changes section is stamped before a delta is taken"),
                )
            }),
            documents: views
                .then(|| self.view_documents_delta(have_revision))
                .flatten(),
            memory: self
                .delta
                .last_memory
                .as_ref()
                .filter(|_| self.delta.memory_revision > have_revision)
                .map(Arc::clone),
            suggestions: self
                .delta
                .last_suggestions
                .as_ref()
                .filter(|_| self.delta.suggestions_revision > have_revision)
                .map(Arc::clone),
            desk: self
                .delta
                .last_desk
                .as_ref()
                .filter(|_| self.delta.desk_revision > have_revision)
                .map(Arc::clone),
            desk_live: self
                .delta
                .last_desk_live
                .as_ref()
                .filter(|_| self.delta.desk_live_revision > have_revision)
                .map(Arc::clone),
            desk_jobs: self
                .delta
                .last_desk_jobs
                .as_ref()
                .filter(|_| self.delta.desk_jobs_revision > have_revision)
                .map(Arc::clone),
            desk_mentions: self
                .delta
                .last_desk_mentions
                .as_ref()
                .filter(|_| self.delta.desk_mentions_revision > have_revision)
                .map(Arc::clone),
            desk_threads: self
                .delta
                .last_desk_threads
                .as_ref()
                .filter(|_| self.delta.desk_threads_revision > have_revision)
                .map(Arc::clone),
            session_cards: self
                .delta
                .last_session_cards
                .as_ref()
                .filter(|_| self.delta.session_cards_revision > have_revision)
                .map(Arc::clone),
            desk_commands: self
                .delta
                .last_desk_commands
                .as_ref()
                .filter(|_| self.delta.desk_commands_revision > have_revision)
                .map(Arc::clone),
            access: self
                .delta
                .last_access
                .as_ref()
                .filter(|_| self.delta.access_revision > have_revision)
                .map(Arc::clone),
            automations: self
                .delta
                .last_automations
                .as_ref()
                .filter(|_| self.delta.automations_revision > have_revision)
                .map(Arc::clone),
            link_summaries: self
                .delta
                .last_link_summaries
                .as_ref()
                .filter(|_| self.delta.link_summaries_revision > have_revision)
                .map(Arc::clone),
            link_panel: self
                .delta
                .last_link_panel
                .as_ref()
                .filter(|_| self.delta.link_panel_revision > have_revision)
                .map(Arc::clone),
            session_record: self
                .delta
                .last_session_record
                .as_ref()
                .filter(|_| self.delta.session_record_revision > have_revision)
                .map(Arc::clone),
            session_work_search: self
                .delta
                .last_session_work_search
                .as_ref()
                .filter(|_| self.delta.session_work_search_revision > have_revision)
                .map(Arc::clone),
            session_thread: self
                .delta
                .last_session_thread
                .as_ref()
                .filter(|_| self.delta.session_thread_revision > have_revision)
                .map(Arc::clone),
            session_thread_history: self
                .delta
                .last_session_thread_history
                .as_ref()
                .filter(|_| self.delta.session_thread_history_revision > have_revision)
                .map(Arc::clone),
            session_thread_find: self
                .delta
                .last_session_thread_find
                .as_ref()
                .filter(|_| self.delta.session_thread_find_revision > have_revision)
                .map(Arc::clone),
            // Cloning a section clones the summary's `Arc` and at most the
            // capped answers, never the cards.
            find: self.snapshot.find.clone(),
        }
    }

    /// Stamps each visible View document edited since its last stamped
    /// copy, and the visible set when it changed. Per visible document a
    /// read costs two map lookups and one number comparison; a document is
    /// copied only when it was edited.
    fn stamp_view_documents(&mut self) {
        let visible = self.visible_view_documents();
        for tab_id in &visible {
            let Some(document) = self.editor_documents.get(tab_id) else {
                continue;
            };
            let edit = document.edit_number();
            if self
                .delta
                .documents
                .get(tab_id)
                .is_some_and(|stamped| stamped.edit == edit)
            {
                continue;
            }
            self.delta.revision += 1;
            self.delta.documents.insert(
                tab_id.clone(),
                StampedDocument {
                    revision: self.delta.revision,
                    edit,
                    document: Arc::new(EditorDocumentSnapshot::clone(document)),
                },
            );
        }
        // A document off screen is dropped, so it is sent again, whole, when
        // it comes back: the shell drops it too.
        self.delta
            .documents
            .retain(|tab_id, _| visible.contains(tab_id));
        if visible != self.delta.documents_visible {
            self.delta.revision += 1;
            self.delta.documents_visible_revision = self.delta.revision;
            self.delta.documents_visible = visible;
        }
    }

    /// The `documents` section for a reader at `have_revision`: absent when
    /// nothing in it changed past that revision, complete for a fresh reader.
    fn view_documents_delta(&self, have_revision: u64) -> Option<crate::model::DocumentsDelta> {
        let changed: Vec<_> = self
            .delta
            .documents_visible
            .iter()
            .filter_map(|tab_id| {
                let stamped = self.delta.documents.get(tab_id)?;
                (stamped.revision > have_revision)
                    .then(|| (tab_id.clone(), Arc::clone(&stamped.document)))
            })
            .collect();
        (have_revision == 0
            || self.delta.documents_visible_revision > have_revision
            || !changed.is_empty())
        .then(|| crate::model::DocumentsDelta {
            visible: self.delta.documents_visible.clone(),
            changed,
        })
    }
}

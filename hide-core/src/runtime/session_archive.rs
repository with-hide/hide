//! `세션 보관` and `이어가기` (PRD session-archive): the runtime half of the
//! session archive in `crate::session_archive`.
//!
//! An archive saves its record first and closes nothing until the coalesced
//! writer acknowledges it; the close is the subtree close, deepest first,
//! and none of its closes enters Reopen Closed (D-02, D-03, B9, B10). A
//! resume starts each member through start-in-checkout with the agent's
//! resume arguments on the member's own machine, one at a time through the
//! task slot, and a member leaves the archive when a live row reports its
//! conversation, which also covers a session resumed by hand (B22, B32).
//!
//! Everything here is bookkeeping under the runtime lock; the saves, the
//! closes, the starts and the record deletes run on their own workers.

use super::*;
use crate::session_archive::{
    ARCHIVE_FULL, AdmitRefusal, ArchiveId, ArchivePhase, ArchiveRecord, ArchivedMember,
    ArchivedPull, RESUME_CONFIRM_TIMEOUT_MS, Resume, SessionArchive,
};
use crate::sidebar::SessionAgentSessionPayload;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub(super) struct ArchiveSessionPayload {
    pub(super) pane_id: String,
    /// The operator confirmed stopping the work listed (B6).
    #[serde(default)]
    pub(super) confirmed: bool,
}

#[derive(Debug, Deserialize)]
pub(super) struct ArchiveTargetPayload {
    pub(super) archive_id: String,
    /// One member to resume; absent resumes every archived member (B23, B24).
    #[serde(default)]
    pub(super) session_id: Option<String>,
}

fn log_archive_refusal(pane_id: &str, kind: &str) {
    crate::diagnostic!(serde_json::json!({
        "component": "session_archive", "kind": "session_archive.refused",
        "reason": kind, "pane_id": pane_id,
    }));
}

/// The request id a member's start carries, so its answer is found.
fn resume_request(id: &ArchiveId, session: &str) -> String {
    format!("archive:{}:{session}", id.as_str())
}

impl Runtime {
    /// `archive_session`: save the root and its live descendants, then close
    /// them once the save is acknowledged.
    pub(super) fn request_archive(&mut self, payload: ArchiveSessionPayload) -> bool {
        match self.admit_archive(&payload.pane_id, payload.confirmed) {
            Ok(()) => {}
            Err((kind, message)) => {
                log_archive_refusal(&payload.pane_id, kind);
                self.set_error(kind, message, false);
            }
        }
        true
    }

    /// `hide agent archive <id> [--actor <id>]`: `세션 보관` for the session
    /// registration `id` holds, asked by the agent itself, its parent, or
    /// Desk. It admits the archive the screen's event admits, so a working
    /// session is refused `archive_confirmation_required` unless Desk asks:
    /// the session follows its agent's permission in Settings.
    /// Returns the answer and whether anything changed.
    pub(crate) fn agent_archive_command(
        &mut self,
        device: &str,
        caller: &str,
        expected: &crate::workspace_control::Context,
        id: &str,
        acting: Option<&str>,
    ) -> Result<(serde_json::Value, bool), String> {
        let actor = self.registered_agent_for(device, caller, expected, id, acting, true)?;
        let confirmed = matches!(
            crate::workspace_control::Caller::parse(caller),
            crate::workspace_control::Caller::Desk { .. }
        );
        self.archive_registered(id, &actor, confirmed)
            .map(|answer| (answer, true))
    }

    /// The archive of the session registration `id` runs in its pane,
    /// confirmed only when Desk asks it: a refusal comes back as the screen's error kind with its dot written
    /// as an underscore, which `archive_next_action` words.
    pub(super) fn archive_registered(
        &mut self,
        id: &str,
        actor: &crate::delivery::Actor,
        confirmed: bool,
    ) -> Result<serde_json::Value, String> {
        let pane = actor.pane_id.as_str();
        let row = self
            .archive_rows()
            .find(|agent| agent.pane_id == pane)
            .ok_or("agent_unavailable")?;
        // The pane hosts another conversation than the registration's.
        if !crate::engine::tokens::session_holds(row.session_digest(), actor.session.as_deref()) {
            return Err("agent_unavailable".into());
        }
        self.admit_archive(pane, confirmed).map_err(|(kind, _)| {
            log_archive_refusal(pane, kind);
            kind.replace('.', "_")
        })?;
        Ok(serde_json::json!({"archived": id, "pane_id": pane}))
    }

    /// Why `세션 보관` cannot run on this row now, as an error kind and the
    /// operator's words (B2-B4, B13), or `None` when it can.
    pub(super) fn archive_refusal(
        &self,
        agent: &SidebarAgentSnapshot,
    ) -> Option<(&'static str, String)> {
        if agent.hide_ai.is_some() {
            return Some((
                "archive.not_offered",
                "This agent's work is kept by its own home and is not archived".into(),
            ));
        }
        if agent.delegated || agent.lineage_parent_pane_id.is_some() {
            return Some((
                "archive.delegated",
                "A delegated session is archived with its root session".into(),
            ));
        }
        if let Some(device) = crate::address::pane_device(&agent.pane_id)
            && !self.device_answers(device)
        {
            return Some((
                "archive.device_disconnected",
                format!("{device} is not connected; archive it once it reconnects"),
            ));
        }
        if self.archive_session_of(agent).is_none() {
            return Some((
                "archive.session_unknown",
                "Hide does not know this agent's conversation yet".into(),
            ));
        }
        None
    }

    /// The native session a row reports, proven where this machine reads it.
    fn archive_session_of(&self, agent: &SidebarAgentSnapshot) -> Option<String> {
        self.archive_proof(agent).map(|(session, _)| session)
    }

    /// The row's native session with the reference its resume proves it by.
    /// This machine's rows carry the reference-proven facts; a sleeping row
    /// is drawn from its record after the labels are laid, so its pane's
    /// label proves the session the record kept.
    fn archive_proof(
        &self,
        agent: &SidebarAgentSnapshot,
    ) -> Option<(String, Option<SessionAgentSessionPayload>)> {
        let session = agent.session_id.clone().filter(|id| !id.is_empty())?;
        let reference = agent
            .row_facts
            .as_ref()
            .map(|facts| facts.native_reference.clone());
        match (crate::address::pane_device(&agent.pane_id), reference) {
            (Some(_), reference) => Some((session, reference.flatten())),
            (None, Some(reference)) => Some((session, reference)),
            (None, None) if agent.sleep.is_some() => self
                .label_overlay
                .proven_native(
                    &agent.pane_id,
                    &agent.agent_kind,
                    &SessionAgentSessionPayload {
                        kind: "id".to_owned(),
                        value: session.clone(),
                    },
                )
                .filter(|(proven, _)| *proven == session),
            (None, None) => None,
        }
    }

    /// The machine a row runs on: this core's node or its device.
    fn archive_machine_of(&self, pane_id: &str) -> String {
        crate::address::pane_device(pane_id)
            .unwrap_or(self.node.as_str())
            .to_owned()
    }

    /// The machine is reachable, its panes have been read since, and the
    /// session those panes and rows come from is loaded: before that every
    /// pane there would read as gone.
    fn archive_machine_read(&self, machine: &str) -> bool {
        self.device_answers(machine)
            && self
                .delivery_panes
                .get(machine)
                .is_some_and(|read| read.panes.is_some())
            && (machine == self.node.as_str()
                || self
                    .snapshot
                    .status
                    .remote
                    .iter()
                    .any(|remote| remote.target_id == machine && remote.session.is_some()))
    }

    fn admit_archive(
        &mut self,
        pane_id: &str,
        confirmed: bool,
    ) -> Result<(), (&'static str, String)> {
        let Some(root) = self
            .archive_rows()
            .find(|agent| agent.pane_id == pane_id)
            .cloned()
        else {
            return Err((
                "archive.target_unknown",
                format!("{pane_id} is no longer open; nothing was archived"),
            ));
        };
        if let Some(refusal) = self.archive_refusal(&root) {
            return Err(refusal);
        }
        let machine = self.archive_machine_of(pane_id);
        let session = self
            .archive_session_of(&root)
            .expect("checked by the refusal");
        let existing = self
            .snapshot
            .ui_state
            .session_archive
            .find(&machine, &root.agent_kind, &session)
            .filter(|(_, index)| *index == 0)
            .map(|(id, _)| id.clone());
        if let Some(id) = &existing {
            let record = &self.snapshot.ui_state.session_archive.records[id];
            if record.phase.in_flight() || record.deleting {
                // The same press again converges on the archive running (B11).
                return Ok(());
            }
        }
        let rows = self.archive_rows().cloned().collect::<Vec<_>>();
        let tree = self.archive_tree(&root, &session, &rows);
        // One subtree close carries the whole tree; a larger one is refused
        // here, before anything is saved (B12).
        if tree.len() > super::tree_close::TREE_CLOSE_PANE_LIMIT {
            return Err((
                "archive.too_many",
                format!(
                    "A session with more than {} agents cannot be archived at once; nothing was closed",
                    super::tree_close::TREE_CLOSE_PANE_LIMIT
                ),
            ));
        }
        for (agent, _, _) in &tree {
            if agent.requires_close_status_check {
                return Err((
                    "archive.status_unknown",
                    format!(
                        "The activity of {} is unknown; check its status before archiving. Nothing was closed.",
                        agent.identity_label
                    ),
                ));
            }
            if self.archive_session_of(agent).is_none() {
                return Err((
                    "archive.session_unknown",
                    format!(
                        "Hide does not know {}'s conversation yet; nothing was archived",
                        agent.identity_label
                    ),
                ));
            }
        }
        if !confirmed
            && tree.iter().any(|(agent, _, _)| {
                agent.state.subtree == crate::agent_state::turn::SubtreeState::Working
            })
        {
            return Err((
                "archive.confirmation_required",
                "An agent in this session is working; archive_session requires confirmed=true"
                    .into(),
            ));
        }
        if self.tree_closes_full() {
            return Err((
                "archive.busy",
                "Wait for the closes already running to finish, then archive again".into(),
            ));
        }
        let Some((project_root, project_label, checkout_path)) = self.archive_place(pane_id) else {
            return Err((
                "archive.context_unavailable",
                "This session's checkout is not listed; nothing was archived".into(),
            ));
        };
        let mut members = Vec::new();
        for (agent, parent, depth) in &tree {
            let proof = self.archive_proof(agent).expect("checked above");
            let mut member = self.archive_member(agent, &checkout_path, proof);
            member.registration = self.delivery_registration_of(&agent.pane_id);
            member.parent = parent.clone();
            member.depth = *depth;
            members.push(member);
        }
        let id = match existing {
            Some(id) => id,
            None => ArchiveId::new().map_err(|reason| ("archive.identity", reason.to_owned()))?,
        };
        // A retry keeps the members an earlier close already archived (B11).
        if let Some(earlier) = self.snapshot.ui_state.session_archive.records.get(&id) {
            for member in earlier.held() {
                if member.closed
                    && !members.iter().any(|held| {
                        held.is(&member.machine, &member.kind, &member.native_session_id)
                    })
                {
                    members.push(member.clone());
                }
            }
        }
        let record = ArchiveRecord {
            phase: ArchivePhase::Saving,
            revision: self
                .snapshot
                .ui_state
                .session_archive
                .records
                .get(&id)
                .map_or(1, |record| record.revision + 1),
            archived_at_unix_ms: unix_milliseconds(),
            project_root,
            project_label,
            members,
            reason: None,
            starred_at_unix_ms: self
                .revisit_mark(pane_id)
                .and_then(|mark| mark.starred_at_unix_ms),
            deleting: false,
        };
        self.admit_archive_record(id.clone(), record)
            .map_err(|refusal| match refusal {
                AdmitRefusal::Full => ("archive.full", ARCHIVE_FULL.to_owned()),
                AdmitRefusal::Fault(reason) => ("archive.save_failed", reason.to_owned()),
            })?;
        crate::diagnostic!(serde_json::json!({
            "component": "session_archive", "kind": "session_archive.saving",
            "archive_id": id.as_str(), "pane_id": pane_id, "members": tree.len(),
        }));
        self.persist_ui_state();
        self.refresh_archived_rows();
        Ok(())
    }

    /// `agent`'s conversation, `(native session, reference)` as proven, as
    /// an archive member that has not closed yet: a root holding no
    /// registration, in `checkout_path` when its own pane's checkout is not
    /// listed.
    fn archive_member(
        &self,
        agent: &SidebarAgentSnapshot,
        checkout_path: &str,
        (native_session_id, source_reference): (String, Option<SessionAgentSessionPayload>),
    ) -> ArchivedMember {
        ArchivedMember {
            machine: self.archive_machine_of(&agent.pane_id),
            pane_id: agent.pane_id.clone(),
            kind: agent.agent_kind.clone(),
            native_session_id,
            source_reference,
            cwd: self.archive_pane_cwd(&agent.pane_id),
            checkout_path: self
                .archive_place(&agent.pane_id)
                .map_or_else(|| checkout_path.to_owned(), |(_, _, path)| path),
            title: agent.identity_label.clone(),
            last_line: crate::session_archive::last_line(agent.message.as_deref()),
            pulls: archived_pulls(agent),
            registration: None,
            parent: None,
            depth: 0,
            closed: false,
            resume: Resume::Idle,
            profile: self.launch_profile_of(agent),
        }
    }

    /// What `hide agent end` does with `pane_id`, the pane registration
    /// `session` (its lineage digest) ran in: close it while the pane still
    /// runs that conversation, leave it open when another conversation runs
    /// there, and refuse as [`EndPlan::Unknown`] when an agent shows there but
    /// Hide cannot tell whose conversation it is. Keep the registration's
    /// conversation for 이어가기 when Hide knows its native session (proven by
    /// the label reader, or for kinds that need no file proof, its reported
    /// id). A pane no agent shows in is the registration's own leftover shell,
    /// which the caller closes only while it still runs the terminal the
    /// registration recorded.
    pub(crate) fn end_pane_plan(&self, pane_id: &str, session: Option<&str>) -> EndPlan {
        let Some(row) = self.archive_rows().find(|agent| agent.pane_id == pane_id) else {
            return EndPlan::Shell;
        };
        if row.telemetry_stale {
            return EndPlan::Unknown;
        }
        match (row.session_digest(), session) {
            (Some(current), Some(expected)) if current == expected => {}
            (Some(_), Some(_)) => return EndPlan::OtherAgent,
            _ => return EndPlan::Unknown,
        }
        let Some((project_root, project_label, checkout)) = self.archive_place(pane_id) else {
            return EndPlan::Own(Err(NotKept::CheckoutUnlisted));
        };
        let Some(proof) = self
            .archive_proof(row)
            .or_else(|| Some((row.session_id.clone()?, None)))
        else {
            return EndPlan::Own(Err(NotKept::SessionUnknown));
        };
        EndPlan::Own(Ok(Box::new(EndedConversation {
            project_root,
            project_label,
            member: self.archive_member(row, &checkout, proof),
            starred_at_unix_ms: self
                .revisit_mark(pane_id)
                .and_then(|mark| mark.starred_at_unix_ms),
        })))
    }

    /// Keeps the conversation of an agent `hide agent end` closes, as an
    /// archived session of its own under `보관됨`, where 이어가기 resumes it
    /// as a new root: the registration has ended, so the record holds none.
    /// It is on disk before the pane closes (`state_saved`), so a close that
    /// ends the pane but not the command (a core that dies, a release that
    /// fails after the pane left) still leaves it there; its member closes
    /// once the pane left its machine's listing, so that listing is never
    /// taken for a resume of the conversation. The record this call
    /// admitted, or none when the conversation is archived already.
    pub(crate) fn archive_ended(
        &mut self,
        ended: EndedConversation,
    ) -> Result<Option<ArchiveId>, AdmitRefusal> {
        let EndedConversation {
            project_root,
            project_label,
            mut member,
            starred_at_unix_ms,
        } = ended;
        member.closed = self.pane_left(&member.machine, &member.pane_id);
        let archive = &self.snapshot.ui_state.session_archive;
        if archive
            .find(&member.machine, &member.kind, &member.native_session_id)
            .is_some()
        {
            return Ok(None);
        }
        let pane_id = member.pane_id.clone();
        let id = ArchiveId::new().map_err(AdmitRefusal::Fault)?;
        self.admit_archive_record(
            id.clone(),
            ArchiveRecord {
                phase: ArchivePhase::Archived,
                revision: 1,
                archived_at_unix_ms: unix_milliseconds(),
                project_root,
                project_label,
                members: vec![member],
                reason: None,
                starred_at_unix_ms,
                deleting: false,
            },
        )?;
        crate::diagnostic!(serde_json::json!({
            "component": "session_archive", "kind": "session_archive.agent_ended",
            "archive_id": id.as_str(), "pane_id": pane_id,
        }));
        self.archive_ended_changed();
        Ok(Some(id))
    }

    /// Keeps the conversation of an agent whose pane the restore after its
    /// device's switch closed (PRD device-connect-iroh D-49, B36), from what
    /// the device's engine saved of it: the pane had no holder on the new
    /// connection, so no row of it is read there. The project is the one
    /// whose checkout, as the device lists them now, or else whose
    /// registered folder holds the pane's folder. Whether a record was
    /// kept: a shell holds no conversation, and one archived already stays
    /// as it is.
    pub(super) fn archive_not_carried(
        &mut self,
        device: &str,
        left: &crate::session_sync::NotCarried,
    ) -> Result<bool, &'static str> {
        let Some(kind) = left.agent.clone() else {
            return Ok(false);
        };
        let session = left
            .session
            .clone()
            .filter(|session| !session.is_empty())
            .ok_or(NotKept::SessionUnknown.code())?;
        let within = |folder: &str| {
            left.cwd == folder
                || left
                    .cwd
                    .strip_prefix(folder)
                    .is_some_and(|rest| rest.starts_with('/'))
        };
        let listed = self
            .archive_workspaces(Some(device))
            .iter()
            .flat_map(|workspace| {
                workspace
                    .checkouts
                    .iter()
                    .map(move |checkout| (workspace, checkout))
            })
            .filter(|(_, checkout)| within(&checkout.path))
            .max_by_key(|(_, checkout)| checkout.path.len())
            .map(|(workspace, checkout)| {
                (
                    workspace.path.clone(),
                    workspace.label.clone(),
                    checkout.path.clone(),
                )
            });
        let registered = || {
            self.snapshot
                .ui_state
                .workspace_registrations
                .iter()
                .filter(|project| project.device_id == device && within(&project.path))
                .max_by_key(|project| project.path.len())
                .map(|project| {
                    (
                        project.path.clone(),
                        project.label.clone(),
                        project.path.clone(),
                    )
                })
        };
        let (project_root, project_label, checkout_path) = listed
            .or_else(registered)
            .ok_or(NotKept::CheckoutUnlisted.code())?;
        let pane_id = crate::address::scoped_pane_id(device, &left.pane_id);
        let profile = self
            .snapshot
            .ui_state
            .pane_launches
            .get(&pane_id)
            .filter(|launch| launch.kind == kind)
            .and_then(|launch| launch.profile.clone());
        let starred_at_unix_ms = self
            .revisit_mark(&pane_id)
            .and_then(|mark| mark.starred_at_unix_ms);
        let ended = EndedConversation {
            project_root,
            project_label,
            member: ArchivedMember {
                machine: device.to_owned(),
                pane_id,
                title: left.name.clone().unwrap_or_else(|| kind.clone()),
                kind,
                native_session_id: session,
                source_reference: None,
                cwd: Some(left.cwd.clone()),
                checkout_path,
                last_line: None,
                pulls: Vec::new(),
                registration: None,
                parent: None,
                depth: 0,
                closed: false,
                resume: Resume::Idle,
                profile,
            },
            starred_at_unix_ms,
        };
        self.archive_ended(ended)
            .map(|kept| kept.is_some())
            .map_err(|refusal| match refusal {
                AdmitRefusal::Full => "archive_full",
                AdmitRefusal::Fault(reason) => reason,
            })
    }

    /// Takes back the record [`Self::archive_ended`] admitted for a pane
    /// whose close did not happen: the conversation still runs there, so
    /// it is not under 보관됨. A record whose pane has left is kept.
    pub(crate) fn withdraw_ended(&mut self, id: &ArchiveId) {
        let archive = &mut self.snapshot.ui_state.session_archive;
        if !archive
            .records
            .get(id)
            .is_some_and(|record| record.members.iter().all(|member| !member.closed))
        {
            return;
        }
        archive.records.remove(id);
        crate::diagnostic!(serde_json::json!({
            "component": "session_archive", "kind": "session_archive.agent_end_withdrawn",
            "archive_id": id.as_str(),
        }));
        self.archive_ended_changed();
    }

    fn archive_ended_changed(&mut self) {
        self.persist_ui_state();
        if self.refresh_archived_rows()
            && let Some(context) = self.worker_context.as_ref()
        {
            context.notifier.notify();
        }
    }

    /// Whether `pane_id` is gone from a connected `machine`'s listing; a
    /// disconnected device's absence is not a close.
    fn pane_left(&self, machine: &str, pane_id: &str) -> bool {
        self.device_answers(machine) && !self.pane_listed(pane_id)
    }

    /// The panes of conversations `hide agent end` archived that have left
    /// their machine's listing since.
    fn ended_panes_left(&self) -> HashSet<String> {
        self.snapshot
            .ui_state
            .session_archive
            .records
            .values()
            .filter(|record| record.phase == ArchivePhase::Archived)
            .flat_map(|record| &record.members)
            .filter(|member| !member.closed && self.pane_left(&member.machine, &member.pane_id))
            .map(|member| member.pane_id.clone())
            .collect()
    }

    /// The root, then every live descendant its subtree close would take,
    /// each with its parent's session and its depth; `rows` are
    /// [`Self::archive_rows`].
    fn archive_tree<'a>(
        &self,
        root: &'a SidebarAgentSnapshot,
        session: &str,
        rows: &'a [SidebarAgentSnapshot],
    ) -> Vec<(&'a SidebarAgentSnapshot, Option<String>, u8)> {
        let by_pane = rows
            .iter()
            .map(|agent| (agent.pane_id.as_str(), agent))
            .collect::<HashMap<_, _>>();
        let mut tree = vec![(root, None::<String>, 0u8)];
        let mut index = 0;
        while index < tree.len() {
            let (agent, _, depth) = tree[index];
            let parent_session = self.archive_session_of(agent);
            for child in &agent.lineage_child_pane_ids {
                let Some(child) = by_pane.get(child.as_str()) else {
                    continue;
                };
                if root.close_descendant_pane_ids.contains(&child.pane_id)
                    && !tree
                        .iter()
                        .any(|(held, _, _)| held.pane_id == child.pane_id)
                {
                    tree.push((child, parent_session.clone(), depth.saturating_add(1)));
                }
            }
            index += 1;
        }
        for pane in &root.close_descendant_pane_ids {
            if !tree.iter().any(|(held, _, _)| held.pane_id == *pane)
                && let Some(agent) = by_pane.get(pane.as_str())
            {
                tree.push((agent, Some(session.to_owned()), 1));
            }
        }
        tree
    }

    /// Every agent row on this machine and each connected device.
    fn archive_rows(&self) -> impl Iterator<Item = &SidebarAgentSnapshot> {
        self.snapshot.navigator.agents.iter().chain(
            self.snapshot
                .status
                .remote
                .iter()
                .filter(|remote| remote.state == "connected")
                .filter_map(|remote| remote.session.as_ref())
                .flat_map(|session| session.agents.iter()),
        )
    }

    /// The live conversations, by machine, kind and session, with their pane.
    fn archive_live(&self) -> Vec<(String, String, String, String)> {
        self.archive_rows()
            .filter_map(|agent| {
                Some((
                    self.archive_machine_of(&agent.pane_id),
                    agent.agent_kind.clone(),
                    agent.session_id.clone()?,
                    agent.pane_id.clone(),
                ))
            })
            .collect()
    }

    fn archive_workspaces(&self, device: Option<&str>) -> &[WorkspaceSnapshot] {
        match device {
            None => &self.snapshot.navigator.workspaces,
            Some(device) => self
                .snapshot
                .status
                .remote
                .iter()
                .find(|remote| remote.target_id == device)
                .and_then(|remote| remote.session.as_ref())
                .map_or(&[], |session| session.workspaces.as_slice()),
        }
    }

    /// The project path, its label and the checkout path a pane is in.
    fn archive_place(&self, pane_id: &str) -> Option<(String, String, String)> {
        self.archive_workspaces(crate::address::pane_device(pane_id))
            .iter()
            .find_map(|workspace| {
                workspace.checkouts.iter().find_map(|checkout| {
                    checkout
                        .tabs
                        .iter()
                        .any(|tab| tab.panes.iter().any(|pane| pane.id == pane_id))
                        .then(|| {
                            (
                                workspace.path.clone(),
                                workspace.label.clone(),
                                checkout.path.clone(),
                            )
                        })
                })
            })
    }

    fn archive_pane_cwd(&self, pane_id: &str) -> Option<String> {
        self.archive_workspaces(crate::address::pane_device(pane_id))
            .iter()
            .flat_map(|workspace| &workspace.checkouts)
            .flat_map(|checkout| &checkout.tabs)
            .flat_map(|tab| &tab.panes)
            .find(|pane| pane.id == pane_id)
            .map(|pane| pane.cwd.clone())
            .filter(|cwd| !cwd.trim().is_empty())
    }

    /// The writer's receipt: a saved archive starts its close, a saved
    /// delete removes its row; a failed save closes and removes nothing.
    pub(super) fn ingest_archive_saved(&mut self, saved: &SessionArchive, ok: bool) -> bool {
        let mut changed = false;
        for (id, written) in &saved.records {
            let Some(current) = self.snapshot.ui_state.session_archive.records.get(id) else {
                continue;
            };
            if current.revision != written.revision {
                continue;
            }
            if written.deleting && current.deleting {
                changed = true;
                if ok {
                    let removed = self.snapshot.ui_state.session_archive.records.remove(id);
                    self.release_archive_holds(removed.iter().flat_map(|record| &record.members));
                    // A Conductor's mission goes with its session (PRD
                    // software-factory-conductor D-22, B47).
                    let sessions: Vec<(String, String)> = removed
                        .iter()
                        .flat_map(|record| &record.members)
                        .map(|member| (member.machine.clone(), member.native_session_id.clone()))
                        .collect();
                    self.drop_missions_of(&sessions);
                    // So does every session's own plan (PRD hide-plan B23).
                    self.drop_plans_of(&sessions);
                    crate::diagnostic!(serde_json::json!({
                        "component": "session_archive", "kind": "session_archive.deleted",
                        "archive_id": id.as_str(),
                    }));
                } else {
                    if let Some(record) = self.snapshot.ui_state.session_archive.records.get_mut(id)
                    {
                        record.deleting = false;
                    }
                    self.set_error(
                        "archive.delete_failed",
                        "The archived session could not be removed; it stays in the archive",
                        true,
                    );
                }
                continue;
            }
            if written.phase != ArchivePhase::Saving || current.phase != ArchivePhase::Saving {
                continue;
            }
            changed = true;
            if !ok {
                self.abandon_archive(id, "The archive could not be saved, so nothing was closed");
                continue;
            }
            self.start_archive_close(id);
        }
        if changed {
            self.refresh_archived_rows();
        }
        changed
    }

    /// Drops what a save could not hold: a retry's earlier members stay as
    /// they were, a new record goes.
    fn abandon_archive(&mut self, id: &ArchiveId, message: &str) {
        let archive = &mut self.snapshot.ui_state.session_archive;
        let Some(record) = archive.records.get_mut(id) else {
            return;
        };
        if !record.members.iter().any(|member| member.closed) {
            archive.records.remove(id);
        } else {
            // A retry of a partial close: the root stays open and keeps its
            // place at the head of the record, with the members that closed
            // before, so the record still loads as one tree (B24).
            let mut index = 0;
            record.members.retain(|member| {
                index += 1;
                index == 1 || member.closed
            });
            record.phase = if record.members[0].closed {
                ArchivePhase::Archived
            } else {
                ArchivePhase::CloseFailed
            };
            record.reason = Some(message.to_owned());
            record.revision += 1;
        }
        crate::diagnostic!(serde_json::json!({
            "component": "session_archive", "kind": "session_archive.abandoned",
            "archive_id": id.as_str(), "message": message,
        }));
        self.set_error("archive.save_failed", message, true);
    }

    fn start_archive_close(&mut self, id: &ArchiveId) {
        let Some(record) = self.snapshot.ui_state.session_archive.records.get_mut(id) else {
            return;
        };
        record.phase = ArchivePhase::Closing;
        let root = record.members[0].pane_id.clone();
        let descendants = record
            .members
            .iter()
            .skip(1)
            .filter(|member| !member.closed)
            .map(|member| member.pane_id.clone())
            .collect::<Vec<_>>();
        crate::diagnostic!(serde_json::json!({
            "component": "session_archive", "kind": "session_archive.closing",
            "archive_id": id.as_str(),
        }));
        self.close_tree_for_archive(id.clone(), root, descendants);
    }

    /// Whether an archive is closing this pane, so its close is not kept
    /// for Reopen Closed (B9).
    pub(super) fn archive_closes_pane(&self, pane_id: &str) -> bool {
        self.snapshot
            .ui_state
            .session_archive
            .records
            .values()
            .filter(|record| record.phase == ArchivePhase::Closing)
            .flat_map(|record| &record.members)
            .any(|member| !member.closed && member.pane_id == pane_id)
    }

    /// The subtree close of an archive ended: `closed` are the panes
    /// confirmed gone.
    pub(super) fn finish_archive_close(
        &mut self,
        id: &ArchiveId,
        closed: &HashSet<String>,
        cause: Option<&'static str>,
    ) {
        let Some(record) = self
            .snapshot
            .ui_state
            .session_archive
            .records
            .get(id)
            .filter(|record| record.phase == ArchivePhase::Closing)
        else {
            return;
        };
        // A listed pane already gone on a connected machine closed too; a
        // disconnected device's absence is not a close.
        let gone = record
            .members
            .iter()
            .map(|member| member.pane_id.clone())
            .filter(|pane| {
                closed.contains(pane) || self.pane_left(&self.archive_machine_of(pane), pane)
            })
            .collect::<HashSet<_>>();
        let record = self
            .snapshot
            .ui_state
            .session_archive
            .records
            .get_mut(id)
            .expect("checked above");
        for member in &mut record.members {
            member.closed |= gone.contains(&member.pane_id);
        }
        record.revision += 1;
        let total = record.members.len();
        let open = record
            .members
            .iter()
            .filter(|member| !member.closed)
            .count();
        if record.members[0].closed {
            // The root waited on every listed descendant, so it closed last.
            record.members.retain(|member| member.closed);
            record.phase = ArchivePhase::Archived;
            record.reason = None;
            crate::diagnostic!(serde_json::json!({
                "component": "session_archive", "kind": "session_archive.archived",
                "archive_id": id.as_str(), "members": record.members.len(),
            }));
        } else {
            let (kind, why) = match cause {
                Some("device_disconnected") => {
                    ("archive.incomplete_disconnected", "its device disconnected")
                }
                Some("timed_out") => ("archive.incomplete_timeout", "the close timed out"),
                _ => ("archive.incomplete", "the close was refused"),
            };
            let message = format!(
                "{open} of {total} could not be closed because {why}, so the session was not archived. Choose Archive session again to retry."
            );
            record.phase = ArchivePhase::CloseFailed;
            record.reason = Some(message.clone());
            if !record.members.iter().any(|member| member.closed) {
                self.snapshot.ui_state.session_archive.records.remove(id);
            }
            crate::diagnostic!(serde_json::json!({
                "component": "session_archive", "kind": "session_archive.close_failed",
                "archive_id": id.as_str(), "open": open, "members": total,
                "cause": cause,
            }));
            self.set_error(kind, message, true);
        }
        self.persist_ui_state();
        self.refresh_archived_rows();
    }

    /// The subtree close was refused before anything started.
    pub(super) fn fail_archive_close(&mut self, id: &ArchiveId, message: String) -> bool {
        if let Some(record) = self.snapshot.ui_state.session_archive.records.get_mut(id)
            && record.phase == ArchivePhase::Closing
        {
            record.revision += 1;
            if record.members.iter().any(|member| member.closed) {
                record.phase = ArchivePhase::CloseFailed;
                record.reason = Some(message.clone());
            } else {
                self.snapshot.ui_state.session_archive.records.remove(id);
            }
            self.persist_ui_state();
            self.refresh_archived_rows();
        }
        self.set_error("archive.incomplete", message, true);
        true
    }

    /// `archive_resume`: every archived member of a record, or one (B21, B24).
    pub(super) fn request_archive_resume(&mut self, payload: ArchiveTargetPayload) -> bool {
        let Some(id) = ArchiveId::parse(&payload.archive_id) else {
            self.set_error("archive.unknown", "That archived session is gone", false);
            return true;
        };
        let Some(record) = self.snapshot.ui_state.session_archive.records.get(&id) else {
            self.set_error("archive.unknown", "That archived session is gone", false);
            return true;
        };
        // A delete the link worker is carrying out takes the record away;
        // nothing starts that its answer would then strand.
        if record.phase.in_flight() || record.deleting || self.archive_deletes_sent.contains(&id) {
            return true;
        }
        if record.phase == ArchivePhase::CloseUnknown {
            self.set_error(
                "archive.close_unknown",
                "Hide cannot say whether this session closed; check its status before resuming it",
                true,
            );
            return true;
        }
        let device = record.members[0].machine.clone();
        if !self.device_answers(&device) {
            self.set_error(
                "archive.device_disconnected",
                format!("{device} is not connected; resume it once it reconnects"),
                true,
            );
            return true;
        }
        let only = payload.session_id.as_deref();
        let mut front = true;
        let record = self
            .snapshot
            .ui_state
            .session_archive
            .records
            .get_mut(&id)
            .expect("checked above");
        let mut asked = 0;
        for member in &mut record.members {
            if !member.closed
                || only.is_some_and(|session| member.native_session_id != session)
                || member.resume.in_flight()
                || matches!(member.resume, Resume::Done { .. })
            {
                continue;
            }
            member.resume = Resume::Queued { front };
            front = false;
            asked += 1;
        }
        if asked == 0 {
            // A second press while one starts starts nothing (B21).
            return true;
        }
        record.revision += 1;
        crate::diagnostic!(serde_json::json!({
            "component": "session_archive", "kind": "session_archive.resume_requested",
            "archive_id": id.as_str(), "members": asked,
        }));
        self.advance_session_archive();
        self.persist_ui_state();
        true
    }

    /// `archive_check`: after a restart, says what an unknown archive or
    /// resume left, and repeats nothing by itself (B34).
    pub(super) fn check_archive_status(&mut self, payload: ArchiveTargetPayload) -> bool {
        let Some(id) = ArchiveId::parse(&payload.archive_id) else {
            return false;
        };
        let Some(record) = self.snapshot.ui_state.session_archive.records.get(&id) else {
            self.set_error("archive.unknown", "That archived session is gone", false);
            return true;
        };
        // Only what a restart left unknown is checked; a save, close or
        // resume still in flight answers for itself.
        if record.phase != ArchivePhase::CloseUnknown
            && !record
                .members
                .iter()
                .any(|member| matches!(member.resume, Resume::Unknown { .. }))
        {
            return false;
        }
        // A pane is read as closed only from a fresh read of a machine Hide
        // can reach: before the first read, or while a device is away, every
        // pane would look gone and a session still open would be archived.
        if let Some(member) = record
            .members
            .iter()
            .find(|member| !self.archive_machine_read(&member.machine))
        {
            self.set_error(
                "archive.device_disconnected",
                format!(
                    "{} cannot be checked until its machine is connected and read",
                    member.title
                ),
                true,
            );
            return true;
        }
        let rows = self
            .archive_rows()
            .filter_map(|agent| {
                Some((
                    self.archive_machine_of(&agent.pane_id),
                    agent.agent_kind.clone(),
                    agent.session_id.clone()?,
                ))
            })
            .collect::<Vec<_>>();
        let live = |member: &ArchivedMember| {
            rows.iter()
                .any(|(machine, kind, session)| member.is(machine, kind, session))
        };
        let listed = |pane: &str| self.pane_listed(pane);
        let mut panes = HashMap::new();
        if let Some(record) = self.snapshot.ui_state.session_archive.records.get(&id) {
            for member in &record.members {
                panes.insert(member.pane_id.clone(), listed(&member.pane_id));
                if let Some(pane) = member.resume.made_pane() {
                    panes.insert(pane.to_owned(), listed(pane));
                }
            }
        }
        let Some(record) = self.snapshot.ui_state.session_archive.records.get_mut(&id) else {
            return false;
        };
        if record.phase == ArchivePhase::CloseUnknown {
            for member in &mut record.members {
                // A pane that is gone with its conversation not live closed.
                member.closed |= !panes[&member.pane_id] && !live(member);
            }
            if record.members[0].closed {
                record.members.retain(|member| member.closed);
                record.phase = ArchivePhase::Archived;
            } else {
                record.phase = ArchivePhase::CloseFailed;
                record.reason = Some(
                    "The session is still open; choose Archive session again to archive it".into(),
                );
            }
        }
        for member in &mut record.members {
            if let Resume::Unknown { pane_id } = &member.resume {
                let pane_id = pane_id.clone().filter(|pane| panes[pane]);
                member.resume = Resume::Failed {
                    reason: "The resume did not finish; resume again to retry".into(),
                    pane_id,
                };
            }
        }
        record.revision += 1;
        if record.members.iter().all(|member| !member.closed) {
            self.snapshot.ui_state.session_archive.records.remove(&id);
        }
        self.persist_ui_state();
        self.advance_session_archive();
        self.refresh_archived_rows();
        true
    }

    /// `archive_delete`: Hide's record lines of the session and its archived
    /// descendants first, then the archive entry (D-15, B29, B30).
    pub(super) fn request_archive_delete(&mut self, payload: ArchiveTargetPayload) -> bool {
        let Some(id) = ArchiveId::parse(&payload.archive_id) else {
            return false;
        };
        let Some(record) = self.snapshot.ui_state.session_archive.records.get(&id) else {
            return false;
        };
        if record.phase.in_flight()
            || record.deleting
            || record
                .members
                .iter()
                .any(|member| member.resume.in_flight())
        {
            self.set_error(
                "archive.delete_busy",
                "Wait for this session's archive or resume to finish, then delete it",
                true,
            );
            return true;
        }
        if let Err(code) = self.send_archive_deletes(std::slice::from_ref(&id)) {
            crate::diagnostic!(serde_json::json!({
                "component": "session_archive", "kind": "session_archive.delete_failed",
                "archive_id": payload.archive_id, "code": code,
            }));
            self.set_error(
                "archive.delete_failed",
                "Hide's record of this session could not be deleted; it stays in the archive",
                true,
            );
            return true;
        }
        self.refresh_archived_rows();
        true
    }

    /// Starts the delete of record `id`, the one way a record leaves the
    /// archive on purpose: the link worker removes its sessions' lines, its
    /// answer (`ingest_archive_record_deleted`) marks it deleting, and the
    /// writer's receipt removes it and releases what it held
    /// (`ingest_archive_saved`).
    fn send_archive_deletes(&mut self, ids: &[ArchiveId]) -> Result<(), String> {
        let requests = ids
            .iter()
            .map(|id| {
                let record = self
                    .snapshot
                    .ui_state
                    .session_archive
                    .records
                    .get(id)
                    .ok_or("archive_record_unknown")?;
                let sessions = record
                    .held()
                    .filter(|member| member.closed)
                    .map(|member| crate::links::ledger::SessionIdentity {
                        device_id: member.machine.clone(),
                        agent: super::links::session_agent(&member.kind)
                            .unwrap_or(member.kind.as_str())
                            .to_owned(),
                        session_id: member.native_session_id.clone(),
                    })
                    .collect();
                Ok((id.as_str().to_owned(), sessions))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let client = self
            .links_work
            .client
            .as_ref()
            .ok_or("links_store_unavailable")?;
        client.delete_session_records(requests)?;
        self.archive_deletes_sent.extend(ids.iter().cloned());
        Ok(())
    }

    /// Both entry points admit once, and use the manual delete's worker and
    /// receipts. If the deletes cannot start, restore the incoming record
    /// before returning the failure; a full mailbox must not grow the archive.
    fn admit_archive_record(
        &mut self,
        id: ArchiveId,
        record: ArchiveRecord,
    ) -> Result<(), AdmitRefusal> {
        let previous = self
            .snapshot
            .ui_state
            .session_archive
            .records
            .get(&id)
            .cloned();
        // An unread book is not an empty protection list. Small admissions
        // need no eviction, but automatic deletion must wait for both books.
        let unavailable = if self.plans.load == super::plans::Load::Loading {
            Some("plans_loading")
        } else if self.plans.load != super::plans::Load::Ready {
            Some("plans_not_ready")
        } else if self.missions.unreadable.is_some() {
            Some("missions_unreadable")
        } else if self.missions.store.is_none() {
            Some("missions_not_ready")
        } else {
            None
        };
        let pinned = archive_pins(&self.missions.book, &self.plans.book, &self.delivery_ledger);
        let admitted = self.snapshot.ui_state.session_archive.admit(
            id.clone(),
            record,
            &|held| self.archive_deletes_sent.contains(held),
            &|record| unavailable.is_some() || pinned(record),
        );
        drop(pinned);
        if admitted == Err(AdmitRefusal::Full)
            && let Some(reason) = unavailable
        {
            crate::diagnostic!(serde_json::json!({
                "component": "session_archive", "kind": "session_archive.eviction_unavailable",
                "archive_id": id.as_str(), "reason": reason,
            }));
        }
        let evicted = admitted?;
        if evicted.is_empty() {
            return Ok(());
        }
        if let Err(code) = self.send_archive_deletes(&evicted) {
            self.snapshot.ui_state.session_archive.records.remove(&id);
            if let Some(previous) = previous {
                self.snapshot
                    .ui_state
                    .session_archive
                    .records
                    .insert(id.clone(), previous);
            }
            crate::diagnostic!(serde_json::json!({
                "component": "session_archive", "kind": "session_archive.eviction_failed",
                "archive_id": id.as_str(), "code": code,
            }));
            return Err(AdmitRefusal::Fault(
                "The archive could not make room; its delete worker is unavailable",
            ));
        }
        for evicted in evicted {
            crate::diagnostic!(serde_json::json!({
                "component": "session_archive", "kind": "session_archive.evicted",
                "archive_id": evicted.as_str(), "for_archive_id": id.as_str(),
                "sessions": self.snapshot.ui_state.session_archive.records[&evicted].members.len(),
            }));
        }
        Ok(())
    }

    /// The link worker's answer to a delete.
    pub(crate) fn ingest_archive_record_deleted(
        &mut self,
        request: String,
        answer: Result<(), String>,
    ) -> bool {
        let Some(id) = ArchiveId::parse(&request) else {
            return false;
        };
        if !self.archive_deletes_sent.remove(&id) {
            return false;
        }
        match answer {
            Ok(()) => {
                if let Some(record) = self.snapshot.ui_state.session_archive.records.get_mut(&id) {
                    record.deleting = true;
                    record.revision += 1;
                    self.persist_ui_state();
                }
            }
            Err(code) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "session_archive", "kind": "session_archive.delete_failed",
                    "archive_id": id.as_str(), "code": code,
                }));
                self.set_error(
                    "archive.delete_failed",
                    "Hide's record of this session could not be deleted; it stays in the archive",
                    true,
                );
            }
        }
        self.refresh_archived_rows();
        true
    }

    /// The link record pruned these sessions, or retention expired archived
    /// sessions it held no line for (B31).
    pub(crate) fn ingest_link_pruned(
        &mut self,
        sessions: Vec<crate::links::ledger::SessionIdentity>,
    ) -> bool {
        // A pruned session's name went with its rows too.
        self.drop_pruned_names(&sessions);
        // A pruned session's plan went with its rows (PRD hide-plan B23).
        let plans = self.drop_plans_of(
            &sessions
                .iter()
                .map(|session| (session.device_id.clone(), session.session_id.clone()))
                .collect::<Vec<_>>(),
        );
        let keys = sessions
            .into_iter()
            .map(|session| (session.device_id, session.agent, session.session_id))
            .collect::<Vec<_>>();
        let before = self.snapshot.ui_state.session_archive.clone();
        if !self.snapshot.ui_state.session_archive.drop_pruned(&keys) {
            return plans;
        }
        let kept = self
            .snapshot
            .ui_state
            .session_archive
            .held_registrations()
            .map(|registration| registration.id.clone())
            .collect::<HashSet<_>>();
        self.release_archive_holds(
            before
                .records
                .values()
                .flat_map(|record| &record.members)
                .filter(|member| {
                    member
                        .registration
                        .as_ref()
                        .is_some_and(|registration| !kept.contains(&registration.id))
                }),
        );
        // A Conductor whose archived session retention removed takes its
        // mission with it, as a delete from the archive does (B47).
        let remaining: HashSet<(&str, &str)> = self
            .snapshot
            .ui_state
            .session_archive
            .records
            .values()
            .flat_map(|record| &record.members)
            .map(|member| (member.machine.as_str(), member.native_session_id.as_str()))
            .collect();
        let gone: Vec<(String, String)> = before
            .records
            .values()
            .flat_map(|record| &record.members)
            .filter(|member| {
                !remaining.contains(&(member.machine.as_str(), member.native_session_id.as_str()))
            })
            .map(|member| (member.machine.clone(), member.native_session_id.clone()))
            .collect();
        self.drop_missions_of(&gone);
        crate::diagnostic!(serde_json::json!({
            "component": "session_archive", "kind": "session_archive.pruned",
            "sessions": keys.len(),
        }));
        self.persist_ui_state();
        self.refresh_archived_rows();
        true
    }

    /// Moves every archive as far as the current rows and task slot allow:
    /// a live row reporting an archived conversation takes it out (B22,
    /// B32), a started resume is confirmed or times out, and the next queued
    /// member starts once the slot is free. Runs on the operation tick and
    /// after each session ingest; cheap while the archive is empty.
    pub(super) fn advance_session_archive(&mut self) -> bool {
        if self.snapshot.ui_state.session_archive.is_empty() {
            return false;
        }
        let now = unix_milliseconds();
        let mut changed = false;
        let live = self.archive_live();
        let left = self.ended_panes_left();
        let task = self.snapshot.task_operation.clone();
        let mut restarred: Vec<(String, u64)> = Vec::new();
        let ids = self
            .snapshot
            .ui_state
            .session_archive
            .records
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        for id in &ids {
            let record = self
                .snapshot
                .ui_state
                .session_archive
                .records
                .get_mut(id)
                .expect("listed above");
            if record.phase.in_flight() || record.phase == ArchivePhase::CloseUnknown {
                continue;
            }
            for member in &mut record.members {
                if !member.closed && left.contains(&member.pane_id) {
                    member.closed = true;
                    record.revision += 1;
                    changed = true;
                }
                if !member.closed || matches!(member.resume, Resume::Done { .. }) {
                    continue;
                }
                if let Some((_, _, _, pane)) = live
                    .iter()
                    .find(|(machine, kind, session, _)| member.is(machine, kind, session))
                {
                    crate::diagnostic!(serde_json::json!({
                        "component": "session_archive", "kind": "session_archive.resumed",
                        "archive_id": id.as_str(), "pane_id": pane,
                    }));
                    member.resume = Resume::Done {
                        pane_id: pane.clone(),
                    };
                    if member.parent.is_none()
                        && let Some(at) = record.starred_at_unix_ms
                    {
                        restarred.push((pane.clone(), at));
                    }
                    record.revision += 1;
                    changed = true;
                    continue;
                }
                let next = match &member.resume {
                    Resume::Starting {
                        task: started,
                        front,
                        ..
                    } => match task.as_ref() {
                        Some(operation) if operation.id == *started => {
                            match (operation.phase.as_str(), operation.agent_phase.as_deref()) {
                                ("failed", _) => Some(Resume::Failed {
                                    reason: operation
                                        .failure
                                        .clone()
                                        .unwrap_or_else(|| "task_operation.failed".into()),
                                    pane_id: None,
                                }),
                                (_, Some("started")) => Some(Resume::Confirming {
                                    pane_id: operation.pane_id.clone().unwrap_or_default(),
                                    since_unix_ms: now,
                                }),
                                (_, Some("failed")) => Some(Resume::Failed {
                                    reason: operation
                                        .agent_reason
                                        .clone()
                                        .unwrap_or_else(|| "agent_start.failed".into()),
                                    pane_id: operation.pane_id.clone(),
                                }),
                                (_, Some("unknown")) => Some(Resume::Unknown {
                                    pane_id: operation.pane_id.clone(),
                                }),
                                _ => None,
                            }
                        }
                        // Another start took the slot: this one's answer is lost.
                        _ => {
                            let _ = front;
                            Some(Resume::Unknown { pane_id: None })
                        }
                    },
                    Resume::Confirming {
                        pane_id,
                        since_unix_ms,
                    } if now.saturating_sub(*since_unix_ms) > RESUME_CONFIRM_TIMEOUT_MS => {
                        Some(Resume::Failed {
                            reason: "The agent was not ready in time; resume again to retry".into(),
                            pane_id: Some(pane_id.clone()),
                        })
                    }
                    _ => None,
                };
                if let Some(next) = next {
                    if let Resume::Failed { reason, .. } = &next {
                        crate::diagnostic!(serde_json::json!({
                            "component": "session_archive", "kind": "session_archive.resume_failed",
                            "archive_id": id.as_str(), "reason": reason,
                        }));
                    }
                    member.resume = next;
                    record.revision += 1;
                    changed = true;
                }
            }
        }
        changed |= self.continue_archived_registrations(now);
        changed |= self.start_next_resume(now);
        // A record whose every member is live again is done. A member a
        // failed close left open is a live session already; one `hide agent
        // end` archived is not live until its pane left and it resumed.
        let before = self.snapshot.ui_state.session_archive.records.len();
        let live_again = |member: &ArchivedMember| {
            matches!(member.resume, Resume::Done { .. }) && member.registration.is_none()
        };
        self.snapshot
            .ui_state
            .session_archive
            .records
            .retain(|_, record| !match record.phase {
                ArchivePhase::Archived => record
                    .members
                    .iter()
                    .all(|member| member.closed && live_again(member)),
                ArchivePhase::CloseFailed => record
                    .members
                    .iter()
                    .filter(|member| member.closed)
                    .all(live_again),
                _ => false,
            });
        changed |= before != self.snapshot.ui_state.session_archive.records.len();
        // A resumed root wears its ★ again, on the conversation it resumed.
        for (pane, at) in restarred {
            let session = self
                .archive_rows()
                .find(|row| row.pane_id == pane)
                .and_then(|row| row.lineage_session.clone());
            self.snapshot.ui_state.revisit_sessions.insert(
                pane,
                crate::agent_state::sessions::RevisitMark {
                    starred_at_unix_ms: Some(at),
                    dismissed_ask_since: None,
                    session,
                },
            );
            changed = true;
        }
        if changed {
            self.persist_ui_state();
        }
        changed | self.refresh_archived_rows()
    }

    /// A resumed member's registration moves to its new pane through the
    /// delivery store's rebind, as a sleep wake's does.
    fn continue_archived_registrations(&mut self, now: u64) -> bool {
        let waiting = self
            .snapshot
            .ui_state
            .session_archive
            .records
            .iter()
            .flat_map(|(id, record)| {
                record
                    .members
                    .iter()
                    .enumerate()
                    .filter_map(move |(index, member)| {
                        match (&member.resume, &member.registration) {
                            (Resume::Done { pane_id }, Some(registration)) => {
                                Some((id.clone(), index, pane_id.clone(), registration.clone()))
                            }
                            _ => None,
                        }
                    })
            })
            .collect::<Vec<_>>();
        let mut changed = false;
        self.archive_registration_waits.retain(|agent, _| {
            waiting
                .iter()
                .any(|(_, _, _, registration)| registration.id == *agent)
        });
        for (id, index, pane, registration) in waiting {
            // The pane it resumed in closed before the delivery store saw it
            // there, or the store has not seen it within the hour a woken
            // sleeper gets: nothing will take the registration over, so it
            // is let go rather than held for a pane that will not answer.
            let since = *self
                .archive_registration_waits
                .entry(registration.id.clone())
                .or_insert(now);
            let gone =
                !self.pane_listed(&pane) && !self.archive_rows().any(|agent| agent.pane_id == pane);
            let step = self.take_over_registration(&registration, &pane, gone, since, now);
            if let super::agent_sleep::Takeover::Released(reason) = step {
                crate::diagnostic!(serde_json::json!({
                    "component": "session_archive", "kind": "session_archive.registration_released",
                    "archive_id": id.as_str(), "agent_id": registration.id, "pane_id": pane,
                    "reason": reason,
                }));
            }
            if step != super::agent_sleep::Takeover::Waiting
                && let Some(record) = self.snapshot.ui_state.session_archive.records.get_mut(&id)
            {
                record.members[index].registration = None;
                record.revision += 1;
                changed = true;
                self.archive_registration_waits.remove(&registration.id);
            }
        }
        changed
    }

    /// Starts the next queued member once the task slot is free: the root
    /// first, each descendant after the one above it (B23).
    fn start_next_resume(&mut self, now: u64) -> bool {
        let starting = self
            .snapshot
            .ui_state
            .session_archive
            .records
            .values()
            .flat_map(|record| &record.members)
            .any(|member| matches!(member.resume, Resume::Starting { .. }));
        if starting
            || self.pending_start_focus()
            || self
                .snapshot
                .task_operation
                .as_ref()
                .is_some_and(|operation| {
                    operation.phase == "working"
                        || operation.agent_phase.as_deref() == Some("starting")
                })
        {
            return false;
        }
        let next = self
            .snapshot
            .ui_state
            .session_archive
            .records
            .iter()
            .find_map(|(id, record)| {
                record
                    .members
                    .iter()
                    .position(|member| matches!(member.resume, Resume::Queued { .. }))
                    .map(|index| (id.clone(), index))
            });
        let Some((id, index)) = next else {
            return false;
        };
        let member = self.snapshot.ui_state.session_archive.records[&id].members[index].clone();
        let Resume::Queued { front } = member.resume else {
            unreachable!("found queued above");
        };
        let request = resume_request(&id, &member.native_session_id);
        let outcome = self.start_member_resume(&member, &request, front);
        let record = self
            .snapshot
            .ui_state
            .session_archive
            .records
            .get_mut(&id)
            .expect("found above");
        record.revision += 1;
        record.members[index].resume = match outcome {
            Ok(task) => Resume::Starting {
                task,
                since_unix_ms: now,
                front,
            },
            Err(reason) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "session_archive", "kind": "session_archive.resume_refused",
                    "archive_id": id.as_str(), "reason": reason,
                }));
                Resume::Failed {
                    reason,
                    pane_id: member.resume.made_pane().map(str::to_owned),
                }
            }
        };
        true
    }

    /// Starts one member: in the tab an earlier attempt made when it is
    /// still there and holds no agent (B26), else in a new tab of its
    /// checkout on its machine.
    fn start_member_resume(
        &mut self,
        member: &ArchivedMember,
        request: &str,
        front: bool,
    ) -> Result<u64, String> {
        let local = member.machine == self.node.as_str();
        if !self.device_answers(&member.machine) {
            return Err(format!("{} is not connected", member.machine));
        }
        if !hide_platform::path::is_wire_absolute(&member.checkout_path) && local {
            return Err("This session's folder is gone".into());
        }
        let reuse = self.archived_resume_pane(member);
        if let Some(pane) = reuse {
            return self.restart_in_pane(member, &pane, request);
        }
        let resume_session_path = member
            .source_reference
            .as_ref()
            .filter(|reference| reference.kind == "path")
            .map(|reference| reference.value.clone());
        self.start_in_checkout(
            super::events::AgentStartInCheckoutPayload {
                target: None,
                confirm_only: false,
                checkout_path: Some(member.checkout_path.clone()),
                device_id: (!local).then(|| member.machine.clone()),
                provider: member.kind.clone(),
                prompt: None,
                model: None,
                effort: None,
                request_id: Some(request.to_owned()),
                resume_session_id: Some(member.native_session_id.clone()),
                resume_session_path,
                // A descendant opens behind the root resumed before it (B23).
                stay_behind: !front,
                profile: None,
                task_key: None,
            },
            member.cwd.clone(),
            super::projects::StartProfile::Recorded(member.profile.as_ref()),
        );
        if let Some(operation) = self
            .snapshot
            .task_operation
            .as_mut()
            .filter(|operation| operation.request_id.as_deref() == Some(request))
        {
            return Ok(operation.id);
        }
        Err(self
            .snapshot
            .status
            .last_error
            .as_ref()
            .filter(|error| error.request_id.as_deref() == Some(request))
            .map_or_else(
                || "The saved conversation could not be resumed".to_owned(),
                |error| error.message.clone(),
            ))
    }

    /// The tab an earlier resume made, when it is still listed and holds no
    /// agent.
    fn archived_resume_pane(&self, member: &ArchivedMember) -> Option<String> {
        let pane = member.resume.made_pane()?;
        (self.pane_listed(pane) && !self.archive_rows().any(|agent| agent.pane_id == pane))
            .then(|| pane.to_owned())
    }

    /// Starts the agent again in a pane an earlier resume made, through the
    /// task slot's own agent start.
    fn restart_in_pane(
        &mut self,
        member: &ArchivedMember,
        pane: &str,
        request: &str,
    ) -> Result<u64, String> {
        let Some(mut arguments) =
            super::projects::resume_session_arguments(&member.kind, &member.native_session_id)
        else {
            return Err("This session cannot be resumed".into());
        };
        arguments.extend(crate::agent_permission::arguments(
            &member.kind,
            &self.agent_permission(&member.machine, &member.kind),
        ));
        let local = member.machine == self.node.as_str();
        let context = if local {
            self.local_worktree_target()?
        } else {
            self.device_worktree_target(&member.machine)?
        };
        let id = self.begin_task_operation(
            "agent_start",
            Some(member.checkout_path.clone()),
            None,
            None,
            Some(member.kind.clone()),
        )?;
        if let Some(operation) = self.snapshot.task_operation.as_mut() {
            operation.request_id = Some(request.to_owned());
            operation.device_id = (!local).then(|| member.machine.clone());
            operation.phase = "ready".into();
            operation.path = Some(member.checkout_path.clone());
            operation.pane_id = Some(pane.to_owned());
            operation.agent_phase = Some("starting".into());
        }
        // As the checkout start an archived member's first attempt went
        // through: no model or effort of its own.
        self.set_task_agent_launch(
            id,
            None,
            arguments,
            hide_agent_adapter::LaunchChoice::default(),
            member
                .profile
                .as_ref()
                .map(|profile| (profile.id.clone(), profile.name.clone())),
        );
        if let Some(launch) = self.task_agent_launch.as_mut() {
            launch.resume_reference = member.source_reference.clone();
        }
        if let Err(message) = crate::worktree_control::spawn_task_agent_start(context, id) {
            self.ingest_task_agent_result(
                id,
                crate::worktree_control::TaskAgentOutcome::Failed(
                    crate::worktree_control::AgentFailure::with_detail(
                        "agent_start.worker_unavailable",
                        message,
                    ),
                ),
            );
        }
        Ok(id)
    }

    /// A record that goes takes its hold on its members' registrations with
    /// it; one whose pane is already gone ends now, as a woken sleeper's
    /// does, instead of waiting for a pane change that will not come.
    fn release_archive_holds<'a>(&mut self, members: impl Iterator<Item = &'a ArchivedMember>) {
        let ids = members
            .filter_map(|member| member.registration.as_ref())
            .map(|registration| registration.id.clone())
            // A move to the pane it resumed in finishes on its own.
            .filter(|id| !self.registration_rebinds.contains_key(id))
            .collect::<Vec<_>>();
        for id in ids {
            self.release_dormant_hold(&id);
        }
    }

    /// Whether the registration of an archived session holds this actor, so
    /// a watch on it is not ended while it is away.
    pub(super) fn archive_holds_actor(&self, actor: &crate::delivery::Actor) -> bool {
        self.snapshot
            .ui_state
            .session_archive
            .held_registrations()
            .any(|registration| registration.actor.same_identity(actor))
    }

    /// Hands the archive's sessions to a link worker that just started.
    pub(super) fn resend_archive_retention(&mut self) {
        self.archive_retention_sent = Arc::default();
        self.refresh_archived_rows();
        if let Some(client) = self.links_work.client.as_ref() {
            client.archived(Arc::clone(&self.archive_retention_sent));
        }
    }

    /// The archived rows the shell draws; true when they changed.
    pub(super) fn refresh_archived_rows(&mut self) -> bool {
        let archive = &self.snapshot.ui_state.session_archive;
        let rows = if archive.is_empty() {
            Vec::new()
        } else {
            // Pull requests are looked up only for records that have any.
            let any_pulls = archive
                .records
                .values()
                .any(|record| record.members.iter().any(|member| !member.pulls.is_empty()));
            let pulls = (if any_pulls {
                self.snapshot.navigator.workspaces.as_slice()
            } else {
                &[]
            })
            .iter()
            .chain(
                self.snapshot
                    .status
                    .remote
                    .iter()
                    .filter(|_| any_pulls)
                    .filter_map(|remote| remote.session.as_ref())
                    .flat_map(|session| session.workspaces.iter()),
            )
            .flat_map(|workspace| &workspace.pull_requests)
            .map(|pull| (pull.url.as_str(), pull.state()))
            .collect::<HashMap<_, _>>();
            let mut rows = archive.snapshots(&|url| pulls.get(url).copied());
            let live = self.archive_live();
            for row in &mut rows {
                let id = ArchiveId::parse(&row.id);
                if id
                    .as_ref()
                    .is_some_and(|id| self.archive_deletes_sent.contains(id))
                {
                    row.phase = crate::session_archive::ArchivedPhase::Deleting;
                }
                // Members kept by a partial close or a failed resume show in
                // their live root's record; once that root is gone on a
                // machine Hide can see, the record stands in 보관됨 itself,
                // so a saved conversation is never left without a row (B24).
                let root_gone = id
                    .as_ref()
                    .and_then(|id| archive.records.get(id))
                    .filter(|record| !record.phase.in_flight())
                    .map(|record| record.root())
                    .is_some_and(|root| {
                        // A root row whose conversation is not reported yet
                        // still holds its pane.
                        self.archive_machine_read(&root.machine)
                            && !self.pane_listed(&root.pane_id)
                            && !root
                                .resume
                                .made_pane()
                                .is_some_and(|pane| self.pane_listed(pane))
                            && !live
                                .iter()
                                .any(|(machine, kind, session, _)| root.is(machine, kind, session))
                    });
                row.listed |= root_gone
                    && row.members.iter().any(|member| {
                        member.resume != crate::session_archive::ArchivedResume::Resumed
                    });
            }
            rows
        };
        let identity = |member: &crate::session_archive::ArchivedMember| {
            crate::links::ledger::SessionIdentity {
                device_id: member.machine.clone(),
                agent: super::links::session_agent(&member.kind)
                    .unwrap_or(member.kind.as_str())
                    .to_owned(),
                session_id: member.native_session_id.clone(),
            }
        };
        let facts = crate::links::store::ArchiveFacts {
            // The link record's retention answers for the closed members too.
            retention: archive
                .records
                .values()
                .flat_map(|record| {
                    record.held().filter(|member| member.closed).map(|member| {
                        crate::links::store::ArchivedSession {
                            session: identity(member),
                            project_root: record.project_root.clone(),
                            archived_at_unix_ms: record.archived_at_unix_ms,
                        }
                    })
                })
                .collect(),
            // Every member a record still holds, saving, closing or resuming
            // included, is kept when the link record makes room.
            held: archive
                .records
                .values()
                .flat_map(|record| record.held().map(identity))
                .collect(),
        };
        if facts != *self.archive_retention_sent {
            self.archive_retention_sent = Arc::new(facts);
            if let Some(client) = self.links_work.client.as_ref() {
                client.archived(Arc::clone(&self.archive_retention_sent));
            }
        }
        if self.snapshot.navigator.archived_sessions == rows {
            return false;
        }
        self.snapshot.navigator.archived_sessions = rows;
        true
    }
}

/// Whether an archived record holds a session something else still needs:
/// the Conductor or a node's worker of a mission that is open, or a plan
/// whose steps are not all finished. Deleting the record would take the
/// mission or the plan with it (`drop_missions_of`, `drop_plans_of`), which
/// only the operator's own delete may do, so such a record never makes room
/// for a newer one. Read once, on the first record asked about.
fn archive_pins<'a>(
    missions: &'a crate::missions::MissionBook,
    plans: &'a BTreeMap<crate::links::ledger::SessionIdentity, crate::plans::Plan>,
    ledger: &'a Result<Arc<crate::delivery::ledger::Ledger>, String>,
) -> impl Fn(&ArchiveRecord) -> bool + 'a {
    let needed = std::cell::OnceCell::new();
    move |record: &ArchiveRecord| {
        // (machine, native session) of Conductors and plans, the worker
        // registrations, and (machine, session digest) of those workers.
        let (sessions, workers, digests) = needed.get_or_init(|| {
            let open = missions
                .missions
                .iter()
                .filter(|mission| mission.status.open());
            let sessions = open
                .clone()
                .filter_map(|mission| mission.conductor.session.as_ref())
                .chain(
                    plans
                        .values()
                        .filter(|plan| !crate::plans::finished(plan))
                        .map(|plan| &plan.session),
                )
                .map(|session| (session.device_id.clone(), session.session_id.clone()))
                .collect::<HashSet<_>>();
            let workers = open
                .flat_map(|mission| &mission.nodes)
                .flat_map(|node| {
                    node.agent_id
                        .as_deref()
                        .into_iter()
                        .chain(node.checker_agents())
                })
                .map(str::to_owned)
                .collect::<HashSet<_>>();
            let digests = ledger
                .as_ref()
                .map(|ledger| {
                    ledger
                        .agents
                        .iter()
                        .filter(|agent| workers.contains(&agent.id))
                        .filter_map(|agent| {
                            Some((agent.actor.device_id.clone(), agent.actor.session.clone()?))
                        })
                        .collect::<HashSet<_>>()
                })
                .unwrap_or_default();
            (sessions, workers, digests)
        });
        record.members.iter().any(|member| {
            // Without the ledger, an ended worker's native session cannot
            // be matched to its mission registration. Keep it until that
            // identity can be read, rather than treating the failed read
            // as proof that no mission needs it.
            (!workers.is_empty() && ledger.is_err())
                || sessions.contains(&(member.machine.clone(), member.native_session_id.clone()))
                || member
                    .registration
                    .as_ref()
                    .is_some_and(|registration| workers.contains(&registration.id))
                || crate::engine::tokens::session_digest(&member.native_session_id)
                    .is_some_and(|digest| digests.contains(&(member.machine.clone(), digest)))
                || member
                    .source_reference
                    .as_ref()
                    .and_then(|reference| crate::engine::tokens::session_digest(&reference.value))
                    .is_some_and(|digest| digests.contains(&(member.machine.clone(), digest)))
        })
    }
}

/// What `hide agent end` does with the pane a registration ran in.
pub(crate) enum EndPlan {
    /// The pane shows the registration's conversation: it closes, and the
    /// conversation is kept for 이어가기, or [`NotKept`] says why not.
    Own(Result<Box<EndedConversation>, NotKept>),
    /// No agent shows in the pane: the registration's leftover shell, its
    /// own only while it runs the terminal the registration recorded.
    Shell,
    /// Another conversation runs in the pane now; it is left alone.
    OtherAgent,
    /// An agent shows in the pane, but Hide cannot tell whose conversation it
    /// runs (no session reported on the row yet, or stale telemetry): the
    /// pane stays open and `end` refuses with `pane_close_failed` rather than
    /// answering `runtime: ended`. A registration always holds its session
    /// (`validate_records`), so a retry closes the pane once the row is known.
    Unknown,
}

/// Why the conversation of a pane `hide agent end` closes is not kept.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum NotKept {
    /// The pane's checkout is not listed, so no project holds the record.
    CheckoutUnlisted,
    /// Neither the label reader nor the registration names its session.
    SessionUnknown,
}

impl NotKept {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::CheckoutUnlisted => "checkout_unlisted",
            Self::SessionUnknown => "session_unknown",
        }
    }
}

/// The conversation of an agent `hide agent end` closes, kept for 이어가기
/// once its pane closed (`Runtime::archive_ended`).
pub(crate) struct EndedConversation {
    project_root: String,
    project_label: String,
    pub(crate) member: ArchivedMember,
    starred_at_unix_ms: Option<u64>,
}

/// The pull requests a row's own session holds or made, as kept with its
/// archive; each descendant member keeps its own.
fn archived_pulls(agent: &SidebarAgentSnapshot) -> Vec<ArchivedPull> {
    agent
        .pulls
        .iter()
        .flat_map(|list| &list.pulls)
        .filter(|pull| pull.own)
        .map(|pull| ArchivedPull {
            url: pull.url.clone(),
            number: pull.number,
            title: pull.title.clone(),
            state: pull.state,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::ledger::SessionIdentity;
    use crate::missions::{MissionBook, MissionStatus};
    use crate::session_archive::{fixture_member, fixture_record};

    fn identity(session: &str) -> SessionIdentity {
        SessionIdentity {
            device_id: "node-a".into(),
            agent: "claude".into(),
            session_id: session.into(),
        }
    }

    fn actor(session: &str) -> crate::delivery::Actor {
        crate::delivery::Actor {
            pane_id: format!("w1:{session}"),
            name: session.into(),
            kind: "claude".into(),
            device_id: "node-a".into(),
            session: crate::engine::tokens::session_digest(session),
        }
    }

    fn plan(session: &str, status: &str) -> crate::plans::Plan {
        serde_json::from_value(serde_json::json!({
            "session": identity(session),
            "steps": [{"key": "a", "title": "A", "status": status}],
            "created_at_unix_ms": 1, "updated_at_unix_ms": 1,
        }))
        .unwrap()
    }

    fn worker(agent: &str) -> serde_json::Value {
        serde_json::json!({
            "key": agent, "title": agent, "kind": "change", "status": "working",
            "agent_id": agent,
        })
    }

    fn registration_of(agent: &str, session: &str) -> crate::coordination::AgentRecord {
        crate::coordination::AgentRecord {
            id: agent.into(),
            name: None,
            machine: "node-a".into(),
            host_scope: "node-a".into(),
            native_machine: "node-a".into(),
            session: session.into(),
            instance: "i".into(),
            terminal_id: None,
            pane: format!("w1:{session}"),
            parent: None,
            origin: None,
            project: None,
            actor: actor(session),
            ended: true,
            ended_explicitly: false,
            forked: false,
            successor: None,
            end: None,
            said_at: None,
            child_turn: None,
        }
    }

    fn full_archive() -> (Runtime, crate::links::worker::LinkClient, Vec<ArchiveId>) {
        let mut runtime = super::super::tests::runtime();
        super::super::tests::ready_archive_protections(&mut runtime);
        let client = crate::links::worker::LinkClient::full_mailbox_for_test();
        runtime.links_work.client = Some(client.clone());
        let ids = (0..crate::session_archive::MAX_ARCHIVED_SESSIONS)
            .map(|n| {
                let id = ArchiveId::new().unwrap();
                runtime.snapshot.ui_state.session_archive.records.insert(
                    id.clone(),
                    fixture_record(vec![fixture_member(&format!("old-{n}"), None)], n as u64),
                );
                id
            })
            .collect();
        (runtime, client, ids)
    }

    fn incoming(runtime: &mut Runtime, name: &str) -> Result<ArchiveId, AdmitRefusal> {
        let id = ArchiveId::new().unwrap();
        runtime.admit_archive_record(
            id.clone(),
            fixture_record(vec![fixture_member(name, None)], 1_000),
        )?;
        Ok(id)
    }

    /// Loading and failed restores must never be interpreted as an empty
    /// protection list. Once restored, the oldest waiting plan is protected
    /// and the next oldest root makes room instead (Conductor ruling).
    #[test]
    fn an_unrestored_or_failed_plan_book_blocks_eviction_until_its_protections_are_read() {
        for failed in [false, true] {
            let (mut runtime, client, ids) = full_archive();
            runtime.plans.load = super::super::plans::Load::Loading;
            if failed {
                runtime.ingest_plans(Err("restore_failed".into()));
            }
            let (answer, diagnostics) =
                crate::diagnostics::capture(|| incoming(&mut runtime, "new"));
            assert_eq!(answer, Err(AdmitRefusal::Full));
            assert!(client.deletes_for_test().is_empty());
            assert_eq!(runtime.snapshot.ui_state.session_archive.records.len(), 256);
            let reason = if failed {
                "plans_not_ready"
            } else {
                "plans_loading"
            };
            assert!(
                diagnostics.iter().any(|event| {
                    event["kind"] == "session_archive.eviction_unavailable"
                        && event["reason"] == reason
                }),
                "{diagnostics:?}"
            );

            runtime.ingest_plans(Ok(crate::links::ledger::LedgerAnswer::Plans(vec![plan(
                "old-0", "working",
            )])));
            incoming(&mut runtime, "new").unwrap();
            assert_eq!(client.deletes_for_test()[0].0, ids[1].as_str());
            assert!(!runtime.archive_deletes_sent.contains(&ids[0]));
            assert!(runtime.plans.book.contains_key(&identity("old-0")));
        }
    }

    #[test]
    fn an_unrestored_or_unreadable_mission_book_never_allows_eviction() {
        for failed in [false, true] {
            let (mut runtime, client, ids) = full_archive();
            runtime.missions.store = None;
            if failed {
                runtime.install_mission_store(
                    crate::mission_store::MissionStore::new(runtime.state_path.parent().unwrap()),
                    crate::mission_store::Restored::Unreadable("restore_failed".into()),
                );
            }
            let (answer, diagnostics) =
                crate::diagnostics::capture(|| incoming(&mut runtime, "new"));
            assert_eq!(answer, Err(AdmitRefusal::Full));
            assert!(client.deletes_for_test().is_empty());
            assert_eq!(runtime.snapshot.ui_state.session_archive.records.len(), 256);
            let reason = if failed {
                "missions_unreadable"
            } else {
                "missions_not_ready"
            };
            assert!(
                diagnostics.iter().any(|event| {
                    event["kind"] == "session_archive.eviction_unavailable"
                        && event["reason"] == reason
                }),
                "{diagnostics:?}"
            );
            if !failed {
                let mut mission = crate::missions::tests::mission();
                mission.status = MissionStatus::Running;
                mission.conductor.session = Some(identity("old-0"));
                runtime.install_mission_store(
                    crate::mission_store::MissionStore::new(runtime.state_path.parent().unwrap()),
                    crate::mission_store::Restored::Read(MissionBook {
                        missions: vec![mission],
                        next: 2,
                        ..MissionBook::default()
                    }),
                );
                incoming(&mut runtime, "new").unwrap();
                assert_eq!(client.deletes_for_test()[0].0, ids[1].as_str());
                assert!(!runtime.archive_deletes_sent.contains(&ids[0]));
            }
        }
    }

    /// A delete can fail after enqueue, leaving one extra record. It
    /// leaves every archive intact, and the next admission selects two
    /// oldest roots to repair the excess as well as admit the next record.
    fn recovers_after_failed_delete(writer_failure: bool) {
        let (mut runtime, client, ids) = full_archive();
        let first = incoming(&mut runtime, "first-new").unwrap();
        let first_delete = client.deletes_for_test();
        assert_eq!(first_delete.len(), 1);
        assert_eq!(first_delete[0].0, ids[0].as_str());

        let sessions = ids
            .iter()
            .map(|id| {
                let member = runtime.snapshot.ui_state.session_archive.records[id].root();
                identity(&member.native_session_id)
            })
            .collect::<Vec<_>>();
        let store_path = runtime.state_path.with_file_name("delete-links.sqlite3");
        let (mut store, _) = crate::links::store::LinkStore::open(&store_path).unwrap();
        store
            .apply_panes(
                &sessions
                    .iter()
                    .map(|session| crate::links::PaneFact {
                        device_id: session.device_id.clone(),
                        agent: session.agent.clone(),
                        session_id: session.session_id.clone(),
                        cwd: "/repo".into(),
                        branch: None,
                    })
                    .collect::<Vec<_>>(),
                1,
            )
            .unwrap();
        let good_path = runtime.state_path.clone();
        if writer_failure {
            // The worker has committed its real SQLite delete. A file
            // blocks the writer's parent directory, so its receipt fails.
            store.delete_sessions(&first_delete[0].1).unwrap();
            let blocker = good_path.with_file_name("not-a-directory");
            std::fs::write(&blocker, "").unwrap();
            runtime.state_path = blocker.join("state.json");
            assert!(runtime.ingest_archive_record_deleted(first_delete[0].0.clone(), Ok(())));
            runtime.state_path = good_path;
            assert_eq!(store.held(&sessions).unwrap().len(), 255);
        } else {
            assert!(runtime.ingest_archive_record_deleted(
                first_delete[0].0.clone(),
                Err("worker_failed".into())
            ));
            assert_eq!(store.held(&sessions).unwrap().len(), 256);
        }
        let archive = &runtime.snapshot.ui_state.session_archive;
        assert_eq!(
            archive.count(),
            257,
            "only the failed eviction remains over the cap"
        );
        assert!(
            ids.iter().all(|id| archive.records.contains_key(id)),
            "no original archive was lost"
        );
        assert!(archive.records.contains_key(&first));
        assert!(!archive.records[&ids[0]].deleting);
        assert!(
            runtime
                .snapshot
                .status
                .last_error
                .as_ref()
                .unwrap()
                .kind
                .ends_with("failed")
        );

        let second = incoming(&mut runtime, "second-new").unwrap();
        let deletes = client.deletes_for_test();
        assert_eq!(deletes.len(), 3);
        assert_eq!(deletes[1].0, ids[0].as_str());
        assert_eq!(deletes[2].0, ids[1].as_str());
        assert_eq!(runtime.snapshot.ui_state.session_archive.count(), 258);
        for (request, sessions) in &deletes[1..] {
            store.delete_sessions(sessions).unwrap();
            runtime.ingest_archive_record_deleted(request.clone(), Ok(()));
        }
        let archive = &runtime.snapshot.ui_state.session_archive;
        assert_eq!(archive.count(), 256, "the next admission repairs the cap");
        assert!(!archive.records.contains_key(&ids[0]));
        assert!(!archive.records.contains_key(&ids[1]));
        assert!(ids[2..].iter().all(|id| archive.records.contains_key(id)));
        assert!(archive.records.contains_key(&first));
        assert!(archive.records.contains_key(&second));
        drop(store);
        let (store, _) = crate::links::store::LinkStore::open(&store_path).unwrap();
        assert_eq!(store.held(&sessions).unwrap().len(), 254);
    }

    #[test]
    fn an_eviction_worker_error_preserves_records_and_the_next_admission_restores_the_cap() {
        recovers_after_failed_delete(false);
    }

    #[test]
    fn an_eviction_writer_failure_preserves_records_and_the_next_admission_restores_the_cap() {
        recovers_after_failed_delete(true);
    }

    /// The parent's guard: an eviction is automatic, and the delete it
    /// rides takes a Conductor's mission and a session's plan with it, so a
    /// record holding a session an open mission or a waiting plan still
    /// needs never makes room; once the mission closes or the plan finishes
    /// it may.
    #[test]
    fn a_session_of_an_open_mission_or_a_waiting_plan_pins_its_archived_record() {
        const OMP_FILE: &str = "/srv/home/.omp/agent/sessions/--repo--/2026-12-07_omp.jsonl";
        let mut open = crate::missions::tests::mission();
        open.status = MissionStatus::Running;
        open.conductor.session = Some(identity("conductor"));
        open.set_node_records(vec![
            worker("agent-held"),
            worker("agent-ended"),
            worker("agent-omp"),
        ]);
        open.nodes[0].criteria = serde_json::from_value(serde_json::json!([{
            "key": "review", "title": "Review", "kind": "review",
            "checkers": [{"agent_id": "agent-checker", "worker": {"agent": "claude"}}]
        }]))
        .unwrap();
        let mut closed = open.clone();
        closed.id = "mission-2".into();
        closed.status = MissionStatus::Done;
        closed.conductor.session = Some(identity("closed-conductor"));
        closed.set_node_records(vec![worker("agent-of-done")]);
        let missions = MissionBook {
            missions: vec![open, closed],
            next: 3,
            ..MissionBook::default()
        };
        let plans = [
            ("planning", "working"),
            ("planned", "done"),
            ("dropped", "dropped"),
        ]
        .into_iter()
        .map(|(session, status)| (identity(session), plan(session, status)))
        .collect();
        let ledger = Ok(Arc::new(crate::delivery::ledger::Ledger {
            agents: vec![
                registration_of("agent-ended", "worker-ended"),
                registration_of("agent-checker", "checker"),
                registration_of("agent-of-done", "done-worker"),
                // A path-kind agent (omp, Pi, Grok) registers the digest of
                // its session file, not of the header id the label proves.
                registration_of("agent-omp", OMP_FILE),
            ],
            ..Default::default()
        }));
        let pinned = archive_pins(&missions, &plans, &ledger);
        let single = |session: &str| fixture_record(vec![fixture_member(session, None)], 1);
        // A worker archived with its registration held, as 세션 보관 keeps it.
        let mut held = single("worker-held");
        held.members[0].registration = Some(crate::agent_sleep::DormantRegistration {
            id: "agent-held".into(),
            actor: actor("worker-held"),
        });
        assert!(pinned(&single("conductor")), "an open mission's Conductor");
        assert!(pinned(&held), "an open mission's worker, held");
        assert!(
            pinned(&single("worker-ended")),
            "an open mission's worker, ended by hide agent end"
        );
        assert!(pinned(&single("planning")), "a plan that waits");
        assert!(pinned(&single("checker")), "an open mission's checker");
        // An ended path-kind worker is archived under its header id, with
        // its session file as the reference; the file is what matches.
        let mut omp = single("omp-header-id");
        omp.members[0].source_reference = Some(crate::sidebar::SessionAgentSessionPayload {
            kind: "path".into(),
            value: OMP_FILE.into(),
        });
        assert!(pinned(&omp), "an open mission's path-kind worker, ended");
        assert!(
            !pinned(&single("omp-header-id")),
            "the header id alone matches no registration"
        );
        // A descendant pins its whole record.
        assert!(pinned(&fixture_record(
            vec![
                fixture_member("root", None),
                fixture_member("planning", Some("root"))
            ],
            1,
        )));
        for free in [
            "closed-conductor",
            "done-worker",
            "planned",
            "dropped",
            "other",
        ] {
            assert!(!pinned(&single(free)), "{free} pins nothing");
        }
        let unavailable = Err("ledger_unavailable".into());
        assert!(archive_pins(&missions, &plans, &unavailable)(&single(
            "worker-ended"
        )));
    }
}

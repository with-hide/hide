//! What `hide checkout remove` takes from the runtime under its lock: the
//! caller's machine and checkout, the worktree's row, the command's own
//! consent in place of the dialog's checkboxes, and then the removal the
//! dialog starts (`crate::worktree_command`).

use super::Runtime;
use super::events::RemoveWorktreePayload;
use crate::model::{
    AgentStatusCode, WorktreeDeletionBlock, WorktreeRemovalSnapshot, WorktreeSnapshot,
};
use crate::workspace_control::{Caller, Context};
use crate::worktree_command::{RemoveTurn, WorktreeRemove, WorktreesRead};

/// How a removal request was taken: started now, or the same checkout's
/// removal already running, which the caller waits for instead.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RemovalStart {
    Started(u64),
    Running(u64),
}

/// A command's own consent: it judges the listed row under the lock and
/// fills the payload's choices, or refuses before anything is recorded.
pub(crate) type RemovalConsent<'a> =
    dyn Fn(&WorktreeSnapshot, &mut RemoveWorktreePayload) -> Result<(), RemovalRefused> + 'a;

/// Why a removal could not start: the error kind the dialog shows and its
/// sentence, which a command answers as `kind` with `_` for `.`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RemovalRefused {
    pub(crate) kind: &'static str,
    pub(crate) message: String,
    /// The read asked for because the refusal rests on what the last one
    /// said of the worktrees: its answer may not refuse it.
    pub(crate) read: Option<WorktreesRead>,
}

impl RemovalRefused {
    pub(crate) fn new(kind: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            read: None,
        }
    }

    pub(crate) fn until(self, read: WorktreesRead) -> Self {
        Self {
            read: Some(read),
            ..self
        }
    }

    /// The command's refusal code, with the detail its next action carries
    /// when it is one of `worktree_command::DETAILED`.
    fn code(&self) -> String {
        let code = self.kind.replace('.', "_");
        if crate::worktree_command::DETAILED.contains(&code.as_str()) {
            crate::coordination::refusal(&code, &self.message)
        } else {
            code
        }
    }
}

/// An agent in one of these states is still at work or waiting on someone,
/// so closing its pane would cut it off; a finished, idle or stopped agent's
/// pane closes with the worktree, as the dialog closes it.
fn still_at_work(status: AgentStatusCode) -> bool {
    matches!(
        status,
        AgentStatusCode::Working
            | AgentStatusCode::Starting
            | AgentStatusCode::Waiting
            | AgentStatusCode::Question
            | AgentStatusCode::Approval
            | AgentStatusCode::Waking
    )
}

/// The command's consent, judged on the row as it is under the lock: what
/// the dialog asks the operator, `--force` and `--delete-branch` answer.
fn consent(
    command: &WorktreeRemove,
    worktree: &WorktreeSnapshot,
    payload: &mut RemoveWorktreePayload,
) -> Result<(), RemovalRefused> {
    let gate = &worktree.deletion_gate;
    if let Some(blocked) = gate.blocked.as_ref() {
        let mut words = serde_json::to_string(blocked).unwrap_or_default();
        if matches!(blocked, WorktreeDeletionBlock::IgnoredScanUnavailable)
            && let Some(reason) = worktree.ignored_scan_unavailable.as_deref()
        {
            words.push_str(": ");
            words.push_str(reason);
        }
        return Err(RemovalRefused::new("worktree.remove_blocked", words));
    }
    let working = worktree
        .agent_line
        .agents
        .iter()
        .filter(|agent| still_at_work(agent.status_code))
        .map(|agent| format!("{} ({})", agent.label, agent.status_code.english()))
        .collect::<Vec<_>>();
    if !working.is_empty() {
        return Err(RemovalRefused::new(
            "worktree.remove_agent_working",
            working.join(", "),
        ));
    }
    if let Some(discard) = gate.discard.as_ref() {
        if !command.force {
            return Err(RemovalRefused::new(
                "worktree.remove_needs_force",
                discard_words(
                    discard,
                    worktree.unavailable_reason.as_deref().unwrap_or_default(),
                ),
            ));
        }
        payload.discard_changes = true;
        payload.expected_ignored_repositories = worktree.ignored_repositories.clone();
    }
    if command.delete_branch {
        if !gate.can_delete_branch {
            return Err(RemovalRefused::new(
                "worktree.remove_branch_kept",
                "the branch stays",
            ));
        }
        if let Some(loss) = gate.branch_loss.as_ref()
            && !command.force
        {
            return Err(RemovalRefused::new(
                "worktree.remove_branch_unmerged",
                serde_json::to_string(loss).unwrap_or_default(),
            ));
        }
        payload.delete_branch = true;
    }
    Ok(())
}

/// What removing the folder would lose, in the words a caller fixes it by;
/// `unread` is why the worktree's state could not be read.
fn discard_words(discard: &crate::model::WorktreeDiscard, unread: &str) -> String {
    let mut words = Vec::new();
    match discard.changed_files {
        Some(0) => words.push("uncommitted changes".to_owned()),
        Some(files) => words.push(format!("{files} uncommitted or untracked files")),
        None => {}
    }
    if discard.status_unknown {
        words.push(format!(
            "a status Git could not read: {}",
            hide_node_link::worktrees::git_words(unread)
        ));
    }
    if discard.nested {
        words.push("a worktree inside it".to_owned());
    }
    if !discard.ignored_repositories.is_empty() {
        words.push(format!(
            "ignored repositories {}",
            discard.ignored_repositories.join(", ")
        ));
    }
    words.join(", ")
}

impl Runtime {
    /// Admits `hide checkout remove` for `caller` on `device` whose checkout
    /// is `expected`, and starts the removal of the worktree it names on the
    /// caller's machine. Where the last read of that machine's worktrees does
    /// not settle the command, it asks for a new one and starts nothing;
    /// `waited` is that read once the caller waited for it, and the command
    /// is judged on what is known then.
    pub(crate) fn worktree_remove_command(
        &mut self,
        device: &str,
        caller: &str,
        expected: &Context,
        command: &WorktreeRemove,
        waited: Option<&WorktreesRead>,
    ) -> Result<RemoveTurn, String> {
        if !command.valid() {
            return Err("worktree_remove_unknown".into());
        }
        // Desk has no checkout to run in, so it cleans up any worktree on
        // this machine; what removing would lose is never discarded on its
        // word (`--force`), since no card stands in front of it.
        let desk = match Caller::parse(caller) {
            Caller::Desk { grant } => Some(grant),
            _ => None,
        };
        let context = if let Some(grant) = desk {
            if command.force {
                return Err("worktree_remove_desk_no_force".into());
            }
            self.desk_authority(device, grant)?.0
        } else {
            self.resolve_caller(device, Caller::parse(caller))
                .map_err(|refusal| refusal.reason.to_owned())?
        };
        if context != *expected {
            return Err("caller_context_changed".into());
        }
        if context.checkout_path == command.path {
            return Err("worktree_remove_own_checkout".into());
        }
        let linked = (device != self.node.as_str()).then_some(device);
        let root = self
            .listed_worktree(linked, &command.path)
            .map(|(root, _, _)| root);
        if let Some(last) = self.snapshot.worktree_removal.clone().filter(|removal| {
            removal.checkout_path == command.path
                && removal.device_id.as_deref().unwrap_or(self.node.as_str()) == device
        }) {
            let ended = last.phase == "finished";
            match waited {
                // A retry of a removal that already ended is answered by the
                // record of its end, so the same command converges, unless
                // the worktree was made again at the path. Only a list read
                // after the command tells the two apart: an older one may
                // miss the new worktree or still name the removed one. One
                // the host found changed may have changed again since.
                None if ended || crate::worktree_command::misread(&last) => {
                    let read = self.reread_worktrees_on(linked, Some(&last.repository_root));
                    return Ok(self.await_worktrees(read));
                }
                Some(waited) if ended && root.is_none() => {
                    return if self.listed_since(waited, &last.repository_root) {
                        Ok(RemoveTurn::Removal(last.id))
                    } else {
                        // The list could not be read, so nothing says whether
                        // a worktree stands there again.
                        Err("worktree_remove_result_unknown".into())
                    };
                }
                _ => {}
            }
        }
        let payload = RemoveWorktreePayload {
            device_id: Some(device.to_owned()),
            checkout_path: command.path.clone(),
            delete_branch: false,
            discard_changes: false,
            expected_ignored_repositories: Vec::new(),
            close_descendant_pane_ids: Vec::new(),
        };
        let consent = |worktree: &WorktreeSnapshot, payload: &mut RemoveWorktreePayload| {
            consent(command, worktree, payload)
        };
        let started = self.start_git_worktree_removal(payload, Some(&consent));
        crate::diagnostic!(serde_json::json!({
            "component": "worktree_removal", "kind": "command_requested",
            "target": device, "caller": caller,
            "id": match started { Ok(RemovalStart::Started(id) | RemovalStart::Running(id)) => Some(id), Err(_) => None },
            "refused": started.as_ref().err().map(|refused| refused.kind),
        }));
        match started {
            Ok(RemovalStart::Started(id) | RemovalStart::Running(id)) => {
                Ok(RemoveTurn::Removal(id))
            }
            Err(refused) => match (refused.read.clone(), waited) {
                (Some(read), None) => Ok(self.await_worktrees(read)),
                _ => Err(refused.code()),
            },
        }
    }

    /// Has whoever waits for `read` told when it lands, even where it changed
    /// nothing.
    fn await_worktrees(&mut self, read: WorktreesRead) -> RemoveTurn {
        self.awaited_worktrees
            .retain(|awaited| awaited.device != read.device);
        self.awaited_worktrees.push(read.clone());
        RemoveTurn::Read(read)
    }

    /// Whether what is known of `root`'s worktrees is a list Git gave after
    /// `read` was asked for: neither an older one nor one that could not be
    /// read.
    fn listed_since(&self, read: &WorktreesRead, root: &str) -> bool {
        let given = |project: &crate::model::ProjectWorktreesSnapshot| {
            project.root_path == root && project.unavailable_reason.is_none()
        };
        match read.device.as_deref() {
            Some(device) => self.device_worktrees.get(device).is_some_and(|entry| {
                entry.landed >= read.at
                    && entry.unavailable.is_none()
                    && entry.projects.values().any(given)
            }),
            None => {
                self.worktrees_read_landed(read) && self.worktree_catalog.projects.iter().any(given)
            }
        }
    }

    /// Whether `read` landed, or nothing is left that could land it: a device
    /// that went away or whose read could not start.
    pub(crate) fn worktrees_read_landed(&self, read: &WorktreesRead) -> bool {
        match read.device.as_deref() {
            Some(device) => self
                .device_worktrees
                .get(device)
                .is_none_or(|entry| entry.landed >= read.at || entry.in_flight.is_none()),
            None => self.worktrees_answered.as_ref().is_some_and(|answered| {
                answered.generation >= read.at
                    && read.project.as_ref().is_none_or(|(root, count)| {
                        answered
                            .projects
                            .iter()
                            .find(|project| project.root_path == std::path::Path::new(root))
                            .is_none_or(|project| project.generation >= *count)
                    })
            }),
        }
    }

    /// Forgets the awaited reads that landed; answers whether any did, so
    /// whoever waits is told.
    pub(super) fn settle_awaited_worktrees(&mut self) -> bool {
        let mut awaited = std::mem::take(&mut self.awaited_worktrees);
        let asked = awaited.len();
        awaited.retain(|read| !self.worktrees_read_landed(read));
        self.awaited_worktrees = awaited;
        self.awaited_worktrees.len() < asked
    }

    /// Takes which request the worktree catalog stored now answers.
    pub(crate) fn worktrees_answered(
        &mut self,
        request: crate::worktrees::WorktreeRequest,
    ) -> bool {
        self.worktrees_answered = Some(request);
        self.settle_awaited_worktrees()
    }

    /// The removal record `id`, while it is the one the runtime holds.
    pub(crate) fn worktree_removal_record(&self, id: u64) -> Option<&WorktreeRemovalSnapshot> {
        self.snapshot
            .worktree_removal
            .as_ref()
            .filter(|removal| removal.id == id)
    }
}

//! Worktree actions cross the socket boundary before publishing removal readiness.
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use crate::engine::{Engine, EngineError, SharedEngine, Wait};
use serde_json::json;

use crate::checkout_owner::open::{OwnedTab, create_tab_in, open_owner_tab, replace_tab};
use crate::handle::ChangeNotifier;
use crate::model::WorkspaceSnapshot;
use crate::runtime::Runtime;
use crate::workspace;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};

use crate::agent_start::StartError;
use crate::live::{
    CONTROL_WAIT, ControlFailure, LiveContext, RemoteControlContext, current_session, failed,
};
use crate::recent_closed::reopen::export_reopen_layout;
use hide_node_link::git::{BranchConfigKey, GitCommand};
use hide_node_link::process::ProcessStart;
use hide_node_link::protocol::Call;

pub(crate) const CONFIRM_TIMEOUT: Duration = Duration::from_secs(5);
const CONFIRM_POLL: Duration = Duration::from_millis(100);
/// A host's Git checks answer in seconds; a removal deletes a whole folder.
const HOST_CHECK_TIMEOUT: Duration = Duration::from_secs(30);
const HOST_REMOVE_TIMEOUT: Duration = Duration::from_secs(120);
/// A git command on a repository's node: a checkout of a large tree is the
/// slowest; a branch check and a fetch carry the node's own bound.
const GIT_TIMEOUT: Duration = Duration::from_secs(120);
/// A read of a few pids' start times.
const PROCESS_READ_TIMEOUT: Duration = Duration::from_secs(10);

/// Where a worktree task runs: the engine that creates or closes the
/// checkout's panes and the file host that answers its Git checks and runs
/// its removal, both of the device that holds the repository (PRD S5.5
/// B27-B29). This machine is the in-process host and its own engine.
#[derive(Clone)]
pub struct WorktreeTarget {
    engine: SharedEngine,
    host: Arc<dyn crate::node_access::NodeLink>,
    runtime: Weak<Mutex<Runtime>>,
    notifier: ChangeNotifier,
    /// This machine: a purpose is mirrored into the branch description, and
    /// a provider missing from this PATH is refused before the engine is asked.
    local: bool,
}

impl WorktreeTarget {
    pub(crate) fn local(
        context: &LiveContext,
        host: Arc<dyn crate::node_access::NodeLink>,
    ) -> Self {
        Self {
            engine: Arc::clone(&context.engine),
            host,
            runtime: context.runtime.clone(),
            notifier: context.notifier.clone(),
            local: true,
        }
    }

    pub(crate) fn device(
        context: &RemoteControlContext,
        host: Arc<dyn crate::node_access::NodeLink>,
    ) -> Self {
        Self {
            engine: Arc::clone(&context.engine),
            host,
            runtime: context.runtime.clone(),
            notifier: context.notifier.clone(),
            local: false,
        }
    }
}

/// The engine a new tab and the agent started in it go to: this machine's or
/// a device's. A tab needs no file helper, so a device whose helper is not
/// ready can still take one (PRD home-device-rail D-22).
#[derive(Clone)]
pub struct TabTarget {
    engine: SharedEngine,
    connection_generation: Option<u64>,
    runtime: Weak<Mutex<Runtime>>,
    notifier: ChangeNotifier,
    /// The node whose PATH must hold the chosen agent, asked before the engine
    /// is; none for a device, whose own engine answers for its PATH.
    agent_node: Option<Arc<dyn crate::node_access::NodeLink>>,
}

impl TabTarget {
    pub(crate) fn local(context: &LiveContext, generation: u64) -> Self {
        Self {
            engine: Arc::clone(&context.engine),
            runtime: context.runtime.clone(),
            notifier: context.notifier.clone(),
            agent_node: Some(Arc::clone(&context.node)),
            connection_generation: Some(generation),
        }
    }

    pub(crate) fn device(context: &RemoteControlContext) -> Self {
        Self {
            engine: Arc::clone(&context.engine),
            runtime: context.runtime.clone(),
            notifier: context.notifier.clone(),
            agent_node: None,
            connection_generation: None,
        }
    }

    fn check_current(&self, id: u64) -> Result<(), String> {
        let runtime = self.runtime.upgrade().ok_or(TASK_GONE)?;
        let runtime = runtime.lock().map_err(|_| TASK_GONE)?;
        self.check_current_in(&runtime, id)
    }

    fn check_current_in(&self, runtime: &Runtime, id: u64) -> Result<(), String> {
        if !runtime.task_session_control_is_current(id, &self.engine, self.connection_generation)
            || !runtime.group_start_target_is_current(id)
        {
            return Err("session_resume_control_changed".into());
        }
        Ok(())
    }

    fn save_start_effect(
        &self,
        id: u64,
        effect: &crate::start_claim::Effect,
    ) -> Result<(), String> {
        self.check_current(id)?;
        let saved = {
            let runtime = self.runtime.upgrade().ok_or("runtime stopped")?;
            runtime
                .lock()
                .map_err(|_| "runtime unavailable")?
                .save_group_start_effect(id, effect.clone())?
        };
        saved
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| "agent_start.not_saved".to_owned())?
    }

    fn acquire_start_geometry(
        &self,
        request: &CheckoutTabRequest,
    ) -> Result<Option<String>, String> {
        let Some(start) = request
            .start
            .as_ref()
            .filter(|start| start.tab_id.is_some())
        else {
            return Ok(None);
        };
        self.check_current(request.id)?;
        let layout = export_reopen_layout(
            self.engine.as_ref(),
            start.tab_id.as_deref().expect("checked"),
        )?;
        let ready = {
            let runtime = self.runtime.upgrade().ok_or("runtime stopped")?;
            let mut runtime = runtime.lock().map_err(|_| "runtime unavailable")?;
            let device = runtime
                .snapshot()
                .task_operation
                .as_ref()
                .filter(|task| task.id == request.id)
                .and_then(|task| task.device_id.as_deref());
            let pane = device.map_or_else(
                || layout.focused_pane_id.clone(),
                |device| crate::address::scoped_pane_id(device, &layout.focused_pane_id),
            );
            runtime.queue_checkout_start_geometry(request.id, &pane)?
        };
        match ready.recv_timeout(Duration::from_secs(120)) {
            Ok(Ok(id)) => Ok(Some(id)),
            answer => {
                if let Some(runtime) = self.runtime.upgrade()
                    && let Ok(mut runtime) = runtime.lock()
                {
                    runtime.cancel_checkout_start_geometry(request.id);
                }
                match answer {
                    Ok(Err(message)) => Err(message),
                    _ => Err(
                        "The tab's layout is still busy. Check the same start's status again."
                            .into(),
                    ),
                }
            }
        }
    }

    fn check_start_geometry(&self, task: u64, lease: Option<&str>) -> Result<(), String> {
        self.check_current(task)?;
        if let Some(lease) = lease {
            let runtime = self.runtime.upgrade().ok_or("runtime stopped")?;
            if !runtime
                .lock()
                .map_err(|_| "runtime unavailable")?
                .checkout_start_geometry_is_current(task, lease)
            {
                return Err(
                    "The tab's layout changed. Check the original start's status again.".into(),
                );
            }
        }
        Ok(())
    }
}

/// One off-lock host check admits the entire close sequence, including
/// descendants outside the checkout. A refused or unavailable check closes none.
pub fn spawn_worktree_preflight(
    target: WorktreeTarget,
    id: u64,
    outside: Vec<String>,
) -> Result<(), String> {
    thread::Builder::new().name("hide-core-worktree-preflight".into()).spawn(move || {
        let Some(runtime) = target.runtime.upgrade() else { return; };
        let request = match runtime.lock() {
            Ok(guard) => guard.worktree_preflight_request(id),
            Err(_) => return,
        };
        let Some(removal) = request else { return; };
        let result = match crate::node_access::call_as::<Option<hide_node_link::worktrees::Stopped>>(
            target.host.as_ref(),
            hide_node_link::protocol::Call::WorktreeRemovalCheck { removal },
            HOST_REMOVE_TIMEOUT,
        ) {
            Ok(None) => Ok(()),
            Ok(Some(stopped)) => Err(RemovalFailure::new(
                crate::model::WorktreeRemovalNotice::Stopped { stop: stopped.stop, panes_closed: false },
                stopped.message,
            )),
            Err(error) => Err(RemovalFailure::new(
                crate::model::WorktreeRemovalNotice::HostFailed {
                    panes_closed: false,
                    reason: Some(crate::node_access::link_failure_code(&error)),
                },
                format!("{}. No panes were closed.", error.to_string().trim_end_matches('.')),
            )),
        };
        crate::diagnostic!(serde_json::json!({"component":"worktree_removal", "kind":"preflight_finished", "id":id, "accepted":result.is_ok()}));
        if let Ok(mut guard) = runtime.lock() {
            guard.ingest_worktree_preflight_result(id, outside, result);
        }
        target.notifier.notify();
    }).map(|_| ()).map_err(|_| "Worktree preflight worker could not start. No panes were closed; retry the review.".to_owned())
}

pub fn spawn_worktree_close(
    target: WorktreeTarget,
    id: u64,
    checkout_path: String,
    pane_ids: Vec<String>,
) -> Result<(), String> {
    let context = target.clone();
    thread::Builder::new()
        .name("hide-core-worktree-close".into())
        .spawn(move || {
            let result = close_checkout_panes_for_removal(
                context.engine.as_ref(),
                context.host.as_ref(),
                std::slice::from_ref(&checkout_path),
                &pane_ids,
                ProcessWait::for_folder_removal(context.local),
                CONFIRM_TIMEOUT,
            )
            .map_err(|failure| {
                let notice = if failure.running.is_empty() {
                    crate::model::WorktreeRemovalNotice::CloseFailed
                } else {
                    crate::model::WorktreeRemovalNotice::StillRunning {
                        programs: failure.running,
                    }
                };
                RemovalFailure::new(notice, failure.message)
            });
            // This thread is the removal's only executor: it closes the panes,
            // takes the runtime's confirmation, and runs Git itself. No shell
            // reports a completion, so a client cannot claim one.
            let Some(runtime) = context.runtime.upgrade() else {
                return;
            };
            let confirmed = match runtime.lock() {
                Ok(mut guard) => {
                    guard.ingest_worktree_close_result(id, &pane_ids, result);
                    guard.confirmed_worktree_removal(id)
                }
                Err(error) => {
                    trace(
                        &checkout_path,
                        &pane_ids,
                        "publish_failed",
                        Some(&error.to_string()),
                    );
                    return;
                }
            };
            context.notifier.notify();
            let Some(request) = confirmed else {
                return;
            };
            trace(&checkout_path, &pane_ids, "remove_started", None);
            let outcome = remove_on_host(context.host.as_ref(), request);
            trace(
                &checkout_path,
                &pane_ids,
                if outcome.is_ok() {
                    "remove_finished"
                } else {
                    "remove_failed"
                },
                outcome
                    .as_ref()
                    .err()
                    .map(|failure| failure.detail.as_str()),
            );
            match runtime.lock() {
                Ok(mut guard) => {
                    guard.ingest_worktree_removal_result(id, outcome);
                }
                Err(error) => {
                    trace(
                        &checkout_path,
                        &pane_ids,
                        "publish_failed",
                        Some(&error.to_string()),
                    );
                    return;
                }
            }
            context.notifier.notify();
        })
        .map(|_| ())
        .map_err(|error| format!("worktree close worker could not be started: {error}"))
}

/// Runs the confirmed removal on the repository's own host. An answer that
/// never came leaves the removal's effect unknown, which is not a success.
fn remove_on_host(
    host: &dyn crate::node_access::NodeLink,
    removal: hide_node_link::worktrees::ConfirmedRemoval,
) -> Result<hide_node_link::worktrees::Removed, RemovalFailure> {
    use crate::model::WorktreeRemovalNotice;
    let path = removal.checkout_path.clone();
    match crate::node_access::call_as::<hide_node_link::worktrees::RemovalOutcome>(
        host,
        hide_node_link::protocol::Call::WorktreeRemove { removal },
        HOST_REMOVE_TIMEOUT,
    ) {
        // A helper of an older build names no branch; it kept the branch
        // unless the core asked, which its sentence says.
        Ok(outcome) if outcome.removed => Ok(hide_node_link::worktrees::Removed {
            branch: outcome
                .branch
                .unwrap_or(hide_node_link::worktrees::RemovalBranch::Kept),
            message: outcome.message,
        }),
        Ok(outcome) => Err(RemovalFailure::new(
            match outcome.stop {
                Some(stop) => WorktreeRemovalNotice::Stopped {
                    stop,
                    panes_closed: true,
                },
                None => WorktreeRemovalNotice::HostFailed {
                    panes_closed: true,
                    reason: None,
                },
            },
            outcome.message,
        )),
        Err(crate::node_access::LinkError::Unknown(reason)) => Err(RemovalFailure::new(
            WorktreeRemovalNotice::ResultUnknown,
            format!("The removal of {path} was sent but its result is unknown ({reason})."),
        )),
        Err(error) => Err(RemovalFailure::new(
            WorktreeRemovalNotice::HostFailed {
                panes_closed: true,
                reason: Some(crate::node_access::link_failure_code(&error)),
            },
            format!(
                "Worktree removal stopped: {error}. The worktree remains; panes already closed stay closed."
            ),
        )),
    }
}

/// Asks the repository's host whether `branch` may be created; nothing is
/// created by the question.
fn check_new_branch(
    host: &dyn crate::node_access::NodeLink,
    repository_root: &str,
    branch: &str,
) -> Result<(), String> {
    crate::node_access::call_as::<()>(
        host,
        hide_node_link::protocol::Call::BranchCheck {
            path: repository_root.to_owned(),
            branch: branch.to_owned(),
        },
        HOST_CHECK_TIMEOUT,
    )
    .map_err(|error| error.to_string())
}

/// The real path of an existing directory on the repository's host, `None`
/// when there is none there. A host that did not answer is an error, never a
/// missing folder: a real worktree is not rolled back for a helper hiccup.
fn host_directory(
    host: &dyn crate::node_access::NodeLink,
    path: &str,
) -> Result<Option<String>, String> {
    crate::node_access::call_as::<Option<String>>(
        host,
        hide_node_link::protocol::Call::Directory {
            path: path.to_owned(),
        },
        HOST_CHECK_TIMEOUT,
    )
    .map_err(|error| error.to_string())
}

/// `Remove project…`: closes every pane in the project's checkouts and waits
/// for the engine to confirm, the same handshake a worktree deletion uses, then
/// hands the answer to the runtime, which alone removes the registration.
pub fn spawn_workspace_close(
    context: WorktreeTarget,
    workspace_id: String,
    checkout_paths: Vec<String>,
    pane_ids: Vec<String>,
) -> Result<(), String> {
    thread::Builder::new()
        .name("hide-core-workspace-close".into())
        .spawn(move || {
            let result = close_checkout_panes(
                context.engine.as_ref(),
                context.host.as_ref(),
                &checkout_paths,
                &pane_ids,
                ProcessWait::Skip,
                CONFIRM_TIMEOUT,
            );
            if let Some(runtime) = context.runtime.upgrade() {
                match runtime.lock() {
                    Ok(mut guard) => {
                        guard.ingest_workspace_close_result(&workspace_id, result);
                    }
                    Err(error) => {
                        trace(
                            &checkout_paths.join(","),
                            &pane_ids,
                            "publish_failed",
                            Some(&error.to_string()),
                        );
                        return;
                    }
                }
                context.notifier.notify();
            }
        })
        .map(|_| ())
        .map_err(|error| format!("workspace close worker could not be started: {error}"))
}

pub fn spawn_worktree_open(
    context: LiveContext,
    checkout_path: String,
    repository_root: String,
    pane_id: Option<String>,
) -> Result<(), String> {
    thread::Builder::new()
        .name("hide-core-worktree-open".into())
        .spawn(move || {
            let result = open_worktree(
                context.engine.as_ref(),
                &checkout_path,
                &repository_root,
                pane_id.as_deref(),
            );
            if let Some(runtime) = context.runtime.upgrade() {
                match runtime.lock() {
                    Ok(mut guard) => {
                        guard.ingest_worktree_open_result(checkout_path.clone(), result);
                    }
                    Err(error) => {
                        trace(
                            &checkout_path,
                            &[],
                            "publish_failed",
                            Some(&error.to_string()),
                        );
                        return;
                    }
                }
                context.notifier.notify();
            }
        })
        .map(|_| ())
        .map_err(|error| format!("worktree open worker could not be started: {error}"))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorktreeTaskRequest {
    pub id: u64,
    pub repository_root: String,
    pub branch: String,
    pub base_branch: Option<String>,
    pub agent_kind: Option<String>,
    pub focus: bool,
    pub purpose: Option<String>,
    /// The issue token to link the new worktree to (`owner/repo#N` or
    /// `L-N`), written like `set_checkout_issue` writes one, on the
    /// worktree's own machine: this one's or a node's that dials the core,
    /// never a dialed device's, which the runtime leaves this empty for.
    pub issue: Option<String>,
}

/// Why a task failed: the code the screen words and the sentence the log
/// keeps. A worker's error arrives as text; text that is already a reason
/// code (`agent_start.not_saved`, `session_resume_reader_changed`) is that
/// code, and a sentence is the general `task_operation.failed` with the
/// sentence kept for the log.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskFailure {
    pub code: String,
    pub detail: String,
}

impl From<String> for TaskFailure {
    fn from(text: String) -> Self {
        let is_code = !text.is_empty()
            && text.bytes().all(|byte| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'_' | b'.' | b':' | b'-')
            });
        if is_code {
            Self {
                code: text.clone(),
                detail: text,
            }
        } else {
            Self {
                code: "task_operation.failed".to_owned(),
                detail: text,
            }
        }
    }
}

impl From<&str> for TaskFailure {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}

/// Why a worktree removal stopped: the notice the delete dialog words, and
/// the sentence its diagnostic keeps.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemovalFailure {
    pub notice: crate::model::WorktreeRemovalNotice,
    pub detail: String,
}

impl RemovalFailure {
    pub fn new(notice: crate::model::WorktreeRemovalNotice, detail: impl Into<String>) -> Self {
        Self {
            notice,
            detail: detail.into(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorktreeTaskOutcome {
    pub path: String,
    pub pane_id: String,
    /// The tab Hide opened in an existing checkout, so the runtime places it
    /// under `path` rather than under its pane's birth cwd.
    pub created_tab_id: Option<String>,
    /// Worktree creation succeeded even when its optional purpose did not.
    /// The runtime records this as a diagnostic without turning the finished
    /// creation into a failed operation.
    pub purpose_error: Option<String>,
    /// A token-first creation save whose Git write and compensating token
    /// clear both failed. The runtime hides this unconfirmed value so the
    /// completed row follows the creation contract and shows its fallback.
    pub unconfirmed_purpose_token: Option<String>,
    /// Why the requested issue link could not be written; the worktree
    /// exists either way.
    pub issue_error: Option<String>,
    /// How the created pane's shell says it has finished starting, which
    /// the task's agent start waits for.
    pub(crate) shell: crate::agent_start::ShellStart,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PurposeTaskRequest {
    pub id: u64,
    pub checkout_id: String,
    pub repository_root: String,
    pub branch: Option<String>,
    pub session_workspace_id: Option<String>,
    pub purpose: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PurposeTaskOutcome {
    Saved {
        purpose: String,
        token_written: bool,
    },
    GitFailed {
        purpose: String,
        token_written: bool,
        detail: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct PurposeMirrorRequest {
    workspace_id: String,
    repository_root: String,
    branch: String,
    purpose: Option<String>,
}

enum PurposeMirrorMessage {
    Write(PurposeMirrorRequest),
    RemoveIssue {
        repository_root: String,
        branch: String,
        workspace_ids: Vec<String>,
    },
    Stop,
}

/// Mirrors new live workspace purpose values into Git without delaying the
/// session coordinator or taking the runtime lock. Each observed token change
/// is queued once; a failed write is diagnosed and is not retried until a
/// later token change makes a new intent.
pub struct PurposeMirror {
    sender: SyncSender<PurposeMirrorMessage>,
    worker: Option<thread::JoinHandle<()>>,
    observed: BTreeMap<(String, String, String), Option<String>>,
    issue_worktrees: BTreeSet<(String, String, String)>,
}

impl PurposeMirror {
    const QUEUE_CAPACITY: usize = 64;

    /// `node` holds the repositories whose purposes are mirrored.
    pub(crate) fn new(
        engine: SharedEngine,
        node: Arc<dyn crate::node_access::NodeLink>,
    ) -> Result<Self, String> {
        let (sender, receiver) = sync_channel(Self::QUEUE_CAPACITY);
        let worker = thread::Builder::new()
            .name("hide-core-purpose-mirror".to_owned())
            .spawn(move || {
                let git = NodeGit(node.as_ref());
                while let Ok(message) = receiver.recv() {
                    let request = match message {
                        PurposeMirrorMessage::Write(request) => request,
                        PurposeMirrorMessage::Stop => break,
                        PurposeMirrorMessage::RemoveIssue { repository_root, branch, workspace_ids } => {
                            for id in workspace_ids {
                                let result = engine.report_workspace_token(CONTROL_WAIT, &id, "issue", None).map_err(failed("workspace.report_metadata"));
                                if let Err(error) = result {
                                    crate::diagnostic!(serde_json::json!({"component":"checkout_issue","kind":"removed_worktree.token_cleanup_failed","workspace_id":id,"message":error}));
                                }
                            }
                            if let Err(error) = git.run(&repository_root, GitCommand::UnsetBranchConfig { branch, key: BranchConfigKey::Issue }) {
                                crate::diagnostic!(serde_json::json!({"component":"checkout_issue","kind":"removed_worktree.cleanup_failed","message":error}));
                            }
                            continue;
                        }
                    };
                    let branch = request.branch.clone();
                    let key = BranchConfigKey::Description;
                    let command = match request.purpose.clone() {
                        Some(value) => GitCommand::SetBranchConfig { branch, key, value },
                        None => GitCommand::UnsetBranchConfig { branch, key },
                    };
                    let result = git.run(&request.repository_root, command).map(|_| ());
                    match result {
                        Ok(()) => crate::diagnostic!(serde_json::json!({
                            "component": "checkout_purpose",
                            "kind": "mirror.saved",
                            "workspace_id": request.workspace_id,
                            "branch": request.branch,
                        })),
                        Err(message) => crate::diagnostic!(serde_json::json!({
                            "component": "checkout_purpose",
                            "kind": "mirror.failed",
                            "workspace_id": request.workspace_id,
                            "branch": request.branch,
                            "message": message,
                        })),
                    }
                }
            })
            .map_err(|error| format!("purpose mirror worker could not be started: {error}"))?;
        Ok(Self {
            sender,
            worker: Some(worker),
            observed: BTreeMap::new(),
            issue_worktrees: BTreeSet::new(),
        })
    }

    #[cfg(test)]
    fn recording() -> (Self, std::sync::mpsc::Receiver<PurposeMirrorMessage>) {
        let (sender, receiver) = sync_channel(Self::QUEUE_CAPACITY);
        (
            Self {
                sender,
                worker: None,
                observed: BTreeMap::new(),
                issue_worktrees: BTreeSet::new(),
            },
            receiver,
        )
    }

    pub fn sync(
        &mut self,
        spaces: &[workspace::SessionSpace],
        workspaces: &[WorkspaceSnapshot],
        unconfirmed_created_purposes: &HashMap<String, String>,
    ) {
        let current_issues: BTreeSet<_> = workspaces
            .iter()
            .filter(|workspace| workspace.remote_target_id.is_none())
            .flat_map(|workspace| {
                workspace
                    .checkouts
                    .iter()
                    .filter(|checkout| checkout.is_worktree)
                    .filter_map(|checkout| {
                        checkout.branch.as_ref().map(|branch| {
                            (
                                workspace.path.clone(),
                                checkout.path.clone(),
                                branch.clone(),
                            )
                        })
                    })
            })
            .collect();
        let mut retained = current_issues.clone();
        for (root, path, branch) in self.issue_worktrees.difference(&current_issues) {
            let project = workspaces.iter().find(|workspace| &workspace.path == root);
            if project.is_some_and(|project| {
                project
                    .checkouts
                    .iter()
                    .any(|checkout| &checkout.path == path && checkout.branch.is_none())
            }) {
                // Detaching keeps the last branch's cleanup ownership until removal.
                retained.insert((root.clone(), path.clone(), branch.clone()));
                continue;
            }
            // A branch switch or detached HEAD is not a removed worktree.
            if project.is_some_and(|project| {
                !project
                    .checkouts
                    .iter()
                    .any(|checkout| &checkout.path == path)
            }) && let Err(error) = self.sender.try_send(PurposeMirrorMessage::RemoveIssue {
                repository_root: root.clone(),
                branch: branch.clone(),
                workspace_ids: spaces
                    .iter()
                    .filter(|space| {
                        space
                            .cwds
                            .iter()
                            .any(|cwd| Path::new(cwd).starts_with(path))
                    })
                    .map(|space| space.id.clone())
                    .collect(),
            }) {
                retained.insert((root.clone(), path.clone(), branch.clone()));
                crate::diagnostic!(
                    serde_json::json!({"component":"checkout_issue","kind":"cleanup.queue_unavailable","message":error.to_string()})
                );
            }
        }
        self.issue_worktrees = retained;
        let mut current = BTreeSet::new();
        for workspace in workspaces {
            for checkout in &workspace.checkouts {
                let Some(branch) = checkout.branch.as_deref() else {
                    continue;
                };
                let Some(effective) =
                    workspace::effective_checkout_purpose(spaces, workspace, &checkout.path)
                else {
                    continue;
                };
                let key = (
                    workspace::comparison_by_names(Path::new(&workspace.path)),
                    workspace::comparison_by_names(Path::new(&checkout.path)),
                    branch.to_owned(),
                );
                current.insert(key.clone());
                let purpose = effective.purpose.map(str::to_owned);
                if purpose.as_deref().is_some_and(|purpose| {
                    unconfirmed_created_purposes
                        .get(&key.1)
                        .is_some_and(|unconfirmed| unconfirmed == purpose)
                }) {
                    // Do not remember the suppressed value as mirrored. Once
                    // the engine confirms a clear or replacement, the next sync
                    // must treat that visible value as new work.
                    self.observed.remove(&key);
                    continue;
                }
                let previous = self.observed.get(&key);
                let first_live_value =
                    previous.is_none() && (purpose.is_some() || effective.has_shadowed_purpose);
                let changed_value = previous.is_some_and(|value| value != &purpose);
                self.observed.insert(key, purpose.clone());
                if !first_live_value && !changed_value {
                    continue;
                }
                let request = PurposeMirrorRequest {
                    workspace_id: effective.workspace_id.to_owned(),
                    repository_root: workspace.path.clone(),
                    branch: branch.to_owned(),
                    purpose,
                };
                if let Err(error) = self.sender.try_send(PurposeMirrorMessage::Write(request)) {
                    let kind = match error {
                        TrySendError::Full(_) => "mirror.queue_full",
                        TrySendError::Disconnected(_) => "mirror.worker_closed",
                    };
                    crate::diagnostic!(serde_json::json!({
                        "component": "checkout_purpose",
                        "kind": kind,
                        "workspace_id": effective.workspace_id,
                    }));
                }
            }
        }
        self.observed.retain(|key, _| current.contains(key));
    }
}

impl Drop for PurposeMirror {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = self.sender.send(PurposeMirrorMessage::Stop);
            if worker.join().is_err() {
                crate::diagnostic!(serde_json::json!({
                    "component": "checkout_purpose",
                    "kind": "mirror.join_failed",
                }));
            }
        }
    }
}

pub fn spawn_worktree_create(
    context: WorktreeTarget,
    request: WorktreeTaskRequest,
) -> Result<(), String> {
    spawn_worktree_task(context, request, |context, request| {
        check_new_branch(
            context.host.as_ref(),
            &request.repository_root,
            &request.branch,
        )?;
        request.base_branch = new_branch_start(
            context.host.as_ref(),
            &request.repository_root,
            request.base_branch.take(),
        );
        Ok(())
    })
}

/// Where a new branch starts: the commit `origin/<base>` names when the
/// local `base` holds nothing it lacks, so a worktree never starts from a
/// main that was fetched but not pulled; else `base` as given. `None`
/// stands for the branch the repository's own folder has out, which is what
/// the engine starts from without a base. The comparison is read on the
/// repository's machine from what the background fetch last brought; nothing
/// is fetched. The commit, not the remote name, is handed on, so the new
/// branch does not take `origin/<base>` as its upstream.
pub(crate) fn new_branch_start(
    host: &dyn crate::node_access::NodeLink,
    repository_root: &str,
    base: Option<String>,
) -> Option<String> {
    newest_start(&NodeGit(host), repository_root, base)
}

fn newest_start(
    git: &dyn GitCommands,
    repository_root: &str,
    base: Option<String>,
) -> Option<String> {
    // A detached folder has no branch to compare; the engine starts from its HEAD.
    let branch = match &base {
        Some(base) => base.clone(),
        None => match git.run(repository_root, GitCommand::CurrentBranch) {
            Ok(branch) => branch.trim().to_owned(),
            Err(_) => return None,
        },
    };
    if branch == "HEAD" {
        return base;
    }
    let Ok(remote_commit) = git.run(
        repository_root,
        GitCommand::RefCommit {
            name: format!("origin/{branch}"),
        },
    ) else {
        return base;
    };
    let remote_commit = remote_commit.trim().to_owned();
    // A base only origin has starts from origin's commit.
    if git
        .run(
            repository_root,
            GitCommand::HasLocalBranch {
                branch: branch.clone(),
            },
        )
        .is_err()
    {
        return Some(remote_commit);
    }
    // The comparison is against the commit read above, so a fetch landing
    // between the two reads cannot start the branch somewhere unchecked.
    // One that cannot be made (a link that stopped answering) starts from
    // the base as given, as before.
    match git.run(
        repository_root,
        GitCommand::CountCommits {
            base: remote_commit.clone(),
            head: branch.clone(),
        },
    ) {
        Ok(unpushed) if unpushed.trim() == "0" => Some(remote_commit),
        Ok(_) => base,
        Err(error) => {
            crate::diagnostic!(serde_json::json!({
                "component": "worktree_control",
                "kind": "worktree_start.unread",
                "message": error,
            }));
            base
        }
    }
}

/// A worktree on a branch that already exists, a pull request's (PRD
/// overview-lenses-prs D-46): the engine checks out an existing local branch, and
/// a branch only `origin` has is fetched first and made from its
/// remote-tracking ref, which git sets as the new branch's upstream. No other
/// branch name is ever made. The checks run on the repository's own machine
/// (`context.host`), this one's or a node's.
pub fn spawn_existing_branch_worktree(
    context: WorktreeTarget,
    request: WorktreeTaskRequest,
) -> Result<(), String> {
    spawn_worktree_task(context, request, |context, request| {
        request.base_branch = existing_branch_base(
            &NodeGit(context.host.as_ref()),
            &request.repository_root,
            &request.branch,
        )?;
        Ok(())
    })
}

/// `None` when `branch` is a local branch, else `origin/<branch>` once it
/// has been fetched from `origin`.
fn existing_branch_base(
    git: &dyn GitCommands,
    repository_root: &str,
    branch: &str,
) -> Result<Option<String>, String> {
    let branch = branch.to_owned();
    let has_local = GitCommand::HasLocalBranch {
        branch: branch.clone(),
    };
    if git.run(repository_root, has_local).is_ok() {
        return Ok(None);
    }
    git.run(
        repository_root,
        GitCommand::FetchBranch {
            branch: branch.clone(),
        },
    )
    .map_err(|error| format!("fetch {branch} from origin: {error}"))?;
    Ok(Some(format!("origin/{branch}")))
}

fn spawn_worktree_task(
    context: WorktreeTarget,
    mut request: WorktreeTaskRequest,
    prepare: impl FnOnce(&WorktreeTarget, &mut WorktreeTaskRequest) -> Result<(), String>
    + Send
    + 'static,
) -> Result<(), String> {
    thread::Builder::new()
        .name("hide-core-worktree-create".into())
        .spawn(move || {
            let result = prepare(&context, &mut request).and_then(|()| {
                create_worktree_observing_purpose(
                    context.engine.as_ref(),
                    context.host.as_ref(),
                    context.local,
                    &request,
                    |path, purpose| {
                        if let Some(runtime) = context.runtime.upgrade()
                            && let Ok(mut guard) = runtime.lock()
                        {
                            guard.begin_created_purpose_write(path, purpose);
                        }
                    },
                )
            });
            if let Some(runtime) = context.runtime.upgrade() {
                if let Ok(mut guard) = runtime.lock() {
                    guard.ingest_task_operation_result(
                        request.id,
                        result.map_err(TaskFailure::from),
                    );
                } else {
                    return;
                }
                context.notifier.notify();
            }
            start_task_agent(
                &context.engine,
                &context.runtime,
                &context.notifier,
                context.local.then_some(context.host.as_ref()),
                request.id,
                &|| Ok(()),
            );
        })
        .map(|_| ())
        .map_err(|error| format!("worktree create worker could not be started: {error}"))
}

pub fn spawn_purpose_write(
    context: LiveContext,
    request: PurposeTaskRequest,
) -> Result<(), String> {
    thread::Builder::new()
        .name("hide-core-purpose-write".into())
        .spawn(move || {
            let git = NodeGit(context.node.as_ref());
            let result = write_purpose(context.engine.as_ref(), &git, &request);
            if let Some(runtime) = context.runtime.upgrade() {
                if let Ok(mut guard) = runtime.lock() {
                    guard.ingest_purpose_operation_result(request.id, result);
                } else {
                    return;
                }
                context.notifier.notify();
            }
        })
        .map(|_| ())
        .map_err(|error| format!("purpose worker could not be started: {error}"))
}

#[derive(Clone, Debug)]
pub struct IssueWriteFailure {
    pub detail: String,
    pub unconfirmed_token: bool,
}
impl IssueWriteFailure {
    pub fn unchanged(detail: String) -> Self {
        Self {
            detail,
            unconfirmed_token: false,
        }
    }
}

fn write_issue_metadata(
    engine: &dyn Engine,
    git: &dyn GitCommands,
    request: &PurposeTaskRequest,
    previous: Option<&str>,
) -> Result<(), IssueWriteFailure> {
    let (detail, token_may_have_changed) =
        match write_workspace_metadata(engine, git, request, "issue", BranchConfigKey::Issue) {
            Ok(PurposeTaskOutcome::Saved { .. }) => return Ok(()),
            Ok(PurposeTaskOutcome::GitFailed {
                detail,
                token_written,
                ..
            }) => (detail, token_written),
            // A transport failure can arrive after the server accepted the token.
            Err(detail) => (detail, request.session_workspace_id.is_some()),
        };
    if token_may_have_changed && let Some(workspace_id) = request.session_workspace_id.as_deref() {
        let rollback = engine
            .report_workspace_token(CONTROL_WAIT, workspace_id, "issue", previous)
            .map_err(failed("workspace.report_metadata"));
        if let Err(error) = rollback {
            return Err(IssueWriteFailure {
                detail: format!("{detail}; issue rollback failed: {error}"),
                unconfirmed_token: true,
            });
        }
    }
    Err(IssueWriteFailure::unchanged(detail))
}

/// Where a project's host reads its repository: with this machine's login
/// (`node`, the core's own), in the checkout here or by the repository's
/// name for a project on a node (D-16).
#[derive(Clone)]
pub(crate) struct GhPlace {
    pub node: Arc<dyn crate::node_access::NodeLink>,
    pub place: crate::code_host::Place,
}

/// A checkout's issue link: the branch's `issue` note and its Workspace
/// token, written on the checkout's own machine (`target`: this machine's
/// the engine and node, or a node's), never another's git. A GitHub link reads
/// its issue first (`read`); a Local one names an issue already in the
/// core's store, so nothing is read.
pub(crate) fn spawn_issue_write(
    target: WorktreeTarget,
    read: Option<GhPlace>,
    request: PurposeTaskRequest,
    previous: Option<String>,
) -> Result<(), String> {
    thread::Builder::new()
        .name("hide-core-issue-write".into())
        .spawn(move || {
            let result = (|| {
                let issue = match read {
                    Some(read) if !request.purpose.is_empty() => {
                        let reference =
                            crate::issues::IssueReference::parse(&request.purpose, None)
                                .map_err(IssueWriteFailure::unchanged)?;
                        let issues = read.place.host().issues().ok_or_else(|| {
                            IssueWriteFailure::unchanged(
                                "The project's code host has no issues".to_owned(),
                            )
                        })?;
                        Some(
                            issues
                                .linked(read.node.as_ref(), &read.place, &reference)
                                .map_err(IssueWriteFailure::unchanged)?,
                        )
                    }
                    _ => None,
                };
                write_issue_metadata(
                    target.engine.as_ref(),
                    &NodeGit(target.host.as_ref()),
                    &request,
                    previous.as_deref(),
                )?;
                Ok(issue)
            })();
            if let Some(runtime) = target.runtime.upgrade() {
                if let Ok(mut guard) = runtime.lock() {
                    guard.ingest_issue_operation_result(&request, result);
                }
                target.notifier.notify();
            }
        })
        .map(|_| ())
        .map_err(|error| format!("issue worker could not be started: {error}"))
}

pub fn spawn_remote_purpose_write(
    context: RemoteControlContext,
    request: PurposeTaskRequest,
) -> Result<(), String> {
    thread::Builder::new()
        .name("hide-core-remote-purpose-write".into())
        .spawn(move || {
            let git = EngineOnly;
            let result = write_purpose(context.engine.as_ref(), &git, &request);
            if let Some(runtime) = context.runtime.upgrade() {
                if let Ok(mut guard) = runtime.lock() {
                    guard.ingest_purpose_operation_result(request.id, result);
                } else {
                    return;
                }
                context.notifier.notify();
            }
        })
        .map(|_| ())
        .map_err(|error| format!("remote purpose worker could not be started: {error}"))
}

/// `New agent here`: one new tab whose cwd is the checkout, in the checkout's
/// owner the engine workspace, opened first when none is open (PRD
/// checkout-workspace-binding D-07). The result lands in the same task
/// operation slot the worktree sheet uses, and the shell starts the provider
/// in the returned pane exactly as it does there.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckoutTabRequest {
    pub(crate) start: Option<CheckoutStart>,
    pub id: u64,
    pub agent_kind: Option<String>,
    pub checkout_path: String,
    pub label: String,
    pub host: crate::checkout_owner::TabHost,
    /// Whether the engine focuses the tab it makes; false for a start that stays
    /// behind the operator's screen.
    pub focus: bool,
    pub resume_scope: Option<hide_session::SessionReadScope>,
    pub(crate) resume_reference: Option<crate::sidebar::SessionAgentSessionPayload>,
    /// The folder the tab's shell starts in: the checkout, or a folder inside
    /// it where a resumed conversation ran, since a CLI may find its
    /// conversations by folder; a folder that is gone refuses the start.
    pub cwd: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CheckoutStart {
    pub marker: String,
    pub recovery_only: bool,
    pub tab_id: Option<String>,
    pub settled_tab_id: Option<String>,
    pub agent_already_attempted: bool,
    pub agent_phase: Option<String>,
    pub confirm_only: bool,
    /// Every launch of this claim belonged to an earlier core run, which
    /// ended with its answer; see [`crate::live::ControlFailure::NeverCreated`].
    pub launched_earlier: bool,
    pub effect: Option<crate::start_claim::Effect>,
}

/// What the task's worker starts once the creation is settled: the pane, the
/// agent kind, its first prompt and its CLI arguments.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingAgentStart {
    pub pane_id: String,
    pub kind: String,
    pub prompt: Option<String>,
    pub args: Vec<String>,
    pub resume_scope: Option<hide_session::SessionReadScope>,
    pub(crate) resume_reference: Option<crate::sidebar::SessionAgentSessionPayload>,
    pub(crate) codex_daemon: crate::codex_launch::CodexDaemon,
    pub(crate) shell: crate::agent_start::ShellStart,
    /// The worktree this task made, which an agent that asks for folder
    /// trust is told to trust before it starts there.
    pub(crate) made_worktree: Option<String>,
    /// The profile the agent runs with (`crate::launch::Request::profile`),
    /// `None` for the built-in default.
    pub(crate) profile: Option<(hide_agent_adapter::ProfileId, String)>,
}

/// How starting the chosen agent in a task's created pane ended.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TaskAgentOutcome {
    /// The agent started, with the profile its pane's record keeps (`None`
    /// for the built-in default).
    Started(Option<crate::launch::LaunchProfile>),
    /// The agent started, but its first prompt was not typed in time: it did
    /// not take input within the wait, a question such as its folder trust
    /// question still on its screen, and nothing was typed. The prompt waits
    /// in the pane's line, which types it once the engine says the agent
    /// takes input (`Runtime::send_queued_lines`).
    Waiting(Option<crate::launch::LaunchProfile>),
    /// The engine refused, or the agent is not installed; nothing started.
    Failed(AgentFailure),
    /// The engine did not answer; the agent may be running. The pane says which.
    Unknown(AgentFailure),
}

/// Why a task's agent did not start, as the snapshot carries it: `reason` is
/// the code every start surface words in the window's language (`agent_start.*`,
/// or a session check's own code such as `session_route_unconfirmed`);
/// `detail` is the sentence the diagnostic log keeps (the engine's answer, a link
/// error), which no screen draws; `line` is the last line of the pane's
/// screen when its shell had not finished starting, which the screen quotes
/// and the log never keeps, because it is the operator's terminal content.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentFailure {
    pub reason: String,
    pub detail: Option<String>,
    pub line: Option<String>,
}

impl AgentFailure {
    /// A failure its code says all of.
    pub fn reason(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            detail: None,
            line: None,
        }
    }

    /// A failure with the sentence the log keeps beside its code.
    pub fn with_detail(reason: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            detail: Some(detail.into()),
            line: None,
        }
    }
}

/// A PATH lookup on the node: a directory walk, nothing that should wait.
const AGENT_CHECK_TIMEOUT: Duration = Duration::from_secs(10);

/// Starts the agent the task chose, in the pane the task created, and hands
/// the answer back on its own axis. The creation was already published, so a
/// failure here never hides the worktree or the pane.
fn start_task_agent(
    engine: &Arc<dyn Engine>,
    runtime: &Weak<Mutex<Runtime>>,
    notifier: &ChangeNotifier,
    agent_node: Option<&dyn crate::node_access::NodeLink>,
    id: u64,
    current: &(dyn Fn() -> Result<(), String> + Sync),
) {
    let Some(runtime) = runtime.upgrade() else {
        return;
    };
    // The start holds its profile from here (`launch::holds`): a removal
    // planned meanwhile is refused, and one under way refuses the start.
    let pending = match runtime.lock() {
        Ok(mut guard) => guard.pending_task_agent_start(id).map(|start| {
            let machine = guard.task_agent_machine(id);
            let choice = guard.task_agent_choice(id);
            let held = guard.hold_profile_start(
                &machine,
                crate::launch::Request::new(&start.kind, start.profile.clone())
                    .with_choice(&choice),
            );
            (start, held)
        }),
        Err(_) => return,
    };
    let Some((start, held)) = pending else {
        return;
    };
    let generation = runtime
        .lock()
        .ok()
        .and_then(|runtime| runtime.task_session_control_generation(id, engine));
    let reader = start
        .resume_scope
        .as_ref()
        .map(|_| task_session_node(&runtime, id, &start.kind))
        .transpose();
    // The node that runs the task's pane, this machine's or a device's, which
    // a long start line asks whether the pane's shell is reading.
    let pane_node = task_session_node(&runtime, id, &start.kind).ok();
    let outcome = match (reader, held) {
        (_, Err(refusal)) => {
            TaskAgentOutcome::Failed(AgentFailure::with_detail(refusal.code, refusal.detail))
        }
        (Err(reason), _) => TaskAgentOutcome::Failed(AgentFailure::reason(reason)),
        (Ok(reader), Ok(held)) => {
            let expected = start.clone();
            let current_intent = || -> Result<Option<crate::start_claim::BoundPane>, String> {
                current()?;
                let guard = runtime.lock().map_err(|_| TASK_GONE)?;
                if !guard.task_session_control_is_current(id, engine, generation)
                    || !guard.group_start_target_is_current(id)
                {
                    return Err("session_resume_control_changed".into());
                }
                if guard.pending_task_agent_start(id).as_ref() != Some(&expected) {
                    return Err("session_resume_intent_changed".into());
                }
                let binding = guard.group_start_binding(id)?;
                drop(guard);
                if let Some(reader) = reader.as_ref()
                    && !Arc::ptr_eq(&task_session_node(&runtime, id, &expected.kind)?, reader)
                {
                    return Err("session_resume_intent_changed".into());
                }
                Ok(binding)
            };
            let current_start = || {
                if let Some(binding) = current_intent()? {
                    let node = pane_node
                        .as_ref()
                        .ok_or_else(|| "agent_start.terminal_device_unavailable".to_owned())?;
                    let actual = crate::node_access::pane_terminal(
                        engine.as_ref(),
                        &binding.pane_id,
                        Duration::from_secs(5),
                    )
                    .map_err(|_| "agent_start.terminal_unchecked".to_owned())?;
                    if binding.pane_id != expected.pane_id || actual != binding.identity {
                        return Err("agent_start.terminal_changed".into());
                    }
                    if current_intent()? != Some(binding)
                        || !Arc::ptr_eq(&task_session_node(&runtime, id, &expected.kind)?, node)
                    {
                        return Err("session_resume_intent_changed".into());
                    }
                }
                Ok(())
            };
            let checked = current_session(engine.as_ref(), &current_start);
            let launch_engine: &dyn Engine = checked.as_ref();
            launch_with_prompt_checked(
                launch_engine,
                reader.as_deref().or(agent_node),
                pane_node.as_deref(),
                id,
                start,
                held.hold(),
                &current_start,
            )
        }
    };
    if let Ok(mut guard) = runtime.lock() {
        guard.ingest_task_agent_result(id, outcome);
    } else {
        return;
    }
    notifier.notify();
}

/// Starts the agent with its first prompt (PRD home-device-rail D-26).
///
/// The prompt goes as the CLI's declared argument (after `--`, or agy's
/// `-i`), held through startup questions (folder trust, sign-in) and sent
/// once those are answered. Nothing is ever typed into the pane, because the
/// engine reports an agent on such a question as idle and ready, and a typed
/// prompt would answer the question. A prompt that cannot be passed,
/// or a start the engine refuses, fails the start with the reason; the surface
/// that sent it keeps the text.
#[cfg(test)]
fn launch_with_prompt(
    engine: &dyn Engine,
    agent_node: Option<&dyn crate::node_access::NodeLink>,
    id: u64,
    start: PendingAgentStart,
) -> TaskAgentOutcome {
    launch_with_prompt_checked(engine, agent_node, agent_node, id, start, None, &|| Ok(()))
}

#[allow(clippy::too_many_arguments)] // the task/pane launch identity plus its effect admission
fn launch_with_prompt_checked(
    engine: &dyn Engine,
    agent_node: Option<&dyn crate::node_access::NodeLink>,
    pane_node: Option<&dyn crate::node_access::NodeLink>,
    id: u64,
    start: PendingAgentStart,
    hold: Option<crate::launch::holds::Hold>,
    current: &dyn Fn() -> Result<(), String>,
) -> TaskAgentOutcome {
    let PendingAgentStart {
        pane_id,
        kind,
        prompt,
        args,
        codex_daemon,
        resume_scope,
        resume_reference,
        shell,
        made_worktree,
        profile,
    } = start;
    // The trust is written by the machine that runs the pane: `agent_node`
    // is none for a device, whose own engine answers for its PATH, and a
    // device's worktree still needs its trust recorded there.
    if let Some(path) = made_worktree.as_deref()
        && let Err(refusal) = crate::agent_start::trust_worktree(
            pane_node,
            &kind,
            path,
            profile.as_ref().map(|(id, _)| id),
        )
    {
        return TaskAgentOutcome::Failed(AgentFailure::with_detail(refusal.code, refusal.detail));
    }
    if hide_agent_adapter::builtin_adapter(&kind)
        .filter(|adapter| {
            adapter
                .session
                .is_some_and(|format| format.requires_native_proof())
        })
        .and_then(|adapter| adapter.resume)
        .is_some_and(|dialect| args.first().map(String::as_str) == Some(dialect.resume_flag()))
        && !resume_scope
            .as_ref()
            .is_some_and(|scope| args.get(1) == Some(&scope.id))
    {
        return TaskAgentOutcome::Failed(AgentFailure::reason("session_resume_scope_required"));
    }
    if hide_agent_adapter::builtin_adapter(&kind)
        .and_then(|row| row.start)
        .is_none()
    {
        return TaskAgentOutcome::Failed(AgentFailure::reason("agent_start.no_start_dialect"));
    }
    launch_agent(
        engine,
        agent_node,
        pane_node,
        id,
        &pane_id,
        shell,
        &crate::launch::Request::new(&kind, profile).held(hold),
        args,
        prompt.as_deref(),
        codex_daemon,
        &|account| {
            current()?;
            if let Some(scope) = resume_scope.as_ref() {
                crate::live::confirm_session_launch(
                    agent_node.ok_or("session_route_reader_unavailable")?,
                    &kind,
                    account,
                    &scope.id,
                    Some(&scope.cwd),
                    resume_reference.as_ref(),
                )?;
            }
            current()
        },
    )
    .into()
}

pub fn spawn_task_agent_start(context: WorktreeTarget, id: u64) -> Result<(), String> {
    thread::Builder::new()
        .name("hide-core-task-agent-start".into())
        .spawn(move || {
            let saved = context.runtime.upgrade().and_then(|runtime| {
                runtime
                    .lock()
                    .ok()
                    .and_then(|mut runtime| runtime.group_agent_start_save(id))
            });
            if let Some(saved) = saved
                && !saved
                    .recv_timeout(Duration::from_secs(10))
                    .ok()
                    .and_then(Result::ok)
                    .is_some()
            {
                if let Some(runtime) = context.runtime.upgrade()
                    && let Ok(mut runtime) = runtime.lock()
                {
                    runtime.ingest_task_agent_result(
                        id,
                        TaskAgentOutcome::Failed(AgentFailure::reason("agent_start.not_saved")),
                    );
                }
                context.notifier.notify();
                return;
            }
            start_task_agent(
                &context.engine,
                &context.runtime,
                &context.notifier,
                context.local.then_some(context.host.as_ref()),
                id,
                &|| Ok(()),
            )
        })
        .map(|_| ())
        .map_err(|error| format!("agent start worker could not be started: {error}"))
}

/// How one `agent.start` ended.
enum Launch {
    Started(Option<crate::launch::LaunchProfile>),
    Waiting(Option<crate::launch::LaunchProfile>),
    Failed(AgentFailure),
    Unknown(AgentFailure),
}

impl From<Launch> for TaskAgentOutcome {
    fn from(launch: Launch) -> Self {
        match launch {
            Launch::Started(profile) => TaskAgentOutcome::Started(profile),
            Launch::Waiting(profile) => TaskAgentOutcome::Waiting(profile),
            Launch::Failed(failure) => TaskAgentOutcome::Failed(failure),
            Launch::Unknown(failure) => TaskAgentOutcome::Unknown(failure),
        }
    }
}

#[allow(clippy::too_many_arguments)] // the task/pane launch identity plus its effect admission
fn launch_agent(
    engine: &dyn Engine,
    agent_node: Option<&dyn crate::node_access::NodeLink>,
    pane_node: Option<&dyn crate::node_access::NodeLink>,
    id: u64,
    pane_id: &str,
    shell: crate::agent_start::ShellStart,
    agent: &crate::launch::Request,
    mut args: Vec<String>,
    prompt: Option<&str>,
    codex_daemon: crate::codex_launch::CodexDaemon,
    check: &dyn Fn(&hide_agent_adapter::AccountKey) -> Result<(), String>,
) -> Launch {
    let kind = agent.kind();
    // The profile is asked of the node that runs the pane, before anything
    // is typed there: one gone or refused starts nothing (D-27, B20, B22).
    let launch = match crate::launch::resolve(pane_node, agent) {
        Ok(launch) => launch,
        Err(refusal) => {
            return Launch::Failed(AgentFailure::with_detail(refusal.code, refusal.detail));
        }
    };
    let profile = launch.record();
    // A resumed conversation is proven in the account its profile names.
    let account = crate::launch::LaunchProfile::account_of(profile.as_ref());
    let check = &|| check(&account);
    if let Err(reason) = check() {
        return Launch::Failed(AgentFailure::reason(reason));
    }
    // The engine would type the command into the pane's shell and wait for
    // an agent that can never appear; say so before asking it. A device's
    // PATH is not this machine's, so there its engine answers for it. Asked
    // before every start: how the node starts the program now is what the
    // start names and whether its first input can ride it, asked of the
    // node that runs the pane: a device's for a device's pane.
    // The node looks up the program the engine types for the agent (its
    // definition's first executable), which is not always the kind's name.
    let program = crate::start_prompt::program_of(engine, kind);
    let mut form = None;
    if let Some(node) = agent_node {
        match crate::start_prompt::start_form(node, &program, AGENT_CHECK_TIMEOUT) {
            Ok(Some(answer)) => form = Some(answer),
            Ok(None) => {
                return Launch::Failed(AgentFailure::with_detail(
                    "agent_start.not_installed",
                    format!("{program} is not installed on the daemon's PATH"),
                ));
            }
            Err(error) => {
                return Launch::Failed(AgentFailure::with_detail(
                    "agent_start.install_check_failed",
                    format!("Could not check whether {program} is installed ({error})"),
                ));
            }
        }
    } else if let Some(node) = pane_node {
        form = crate::start_prompt::start_form(node, &program, AGENT_CHECK_TIMEOUT).unwrap_or_else(
            |error| {
                crate::diagnostic!(json!({
                    "component": "task", "kind": "start.form_unread", "task": id,
                    "pane_id": pane_id, "program": program, "cause": error.to_string(),
                }));
                None
            },
        );
    }
    // The first prompt is typed once the agent's screen takes input, and
    // rides the start only in a cell the journey proves
    // (`start_prompt::launched`, docs/delivery.md, The input ladder).
    let mut typed = None;
    let mut launched = None;
    if let Some(prompt) = prompt {
        match crate::start_prompt::launched(kind, &args, prompt, form.as_ref()) {
            Ok(Some(words)) => {
                let (lead, last) = crate::start_prompt::split_carried(words);
                args.extend(lead);
                launched = last;
            }
            Err(crate::start_prompt::Refusal::Prompt(detail)) => {
                return Launch::Failed(AgentFailure::with_detail(
                    "agent_start.invalid_prompt",
                    detail,
                ));
            }
            Ok(None) => typed = Some(prompt),
            Err(crate::start_prompt::Refusal::Start(detail)) => {
                crate::diagnostic!(json!({
                    "component": "task", "kind": "task.launch_refused", "task": id,
                    "pane_id": pane_id, "agent_kind": kind, "detail": detail,
                }));
                typed = Some(prompt);
            }
        }
    }
    let name = crate::fork::task_agent_name(kind, pane_id);
    let codex_daemon =
        crate::codex_launch::resolve_on_node(pane_node.or(agent_node), kind, codex_daemon);
    let start = match engine.prepare_start(crate::engine::AgentLaunch {
        pane_id: pane_id.to_owned(),
        name: name.clone(),
        launch,
        args,
        codex_daemon,
        wakes: false,
        program: form
            .as_ref()
            .and_then(|form| crate::engine::StartProgram::of(&program, form)),
        prompt: launched,
    }) {
        Ok(start) => start,
        // An unread Codex is named by its own code; the rest is a wire fault.
        Err(code) if code == crate::codex_launch::CAPABILITY_UNKNOWN => {
            return Launch::Failed(AgentFailure::reason(code));
        }
        Err(message) => {
            return Launch::Failed(AgentFailure::with_detail("agent_start.failed", message));
        }
    };
    match crate::agent_start::start_at_shell_checked(
        engine,
        pane_node,
        &format!("hide-core:task:{id}:agent"),
        shell,
        &start,
        check,
    ) {
        Ok(_) => match typed.map_or(Launch::Started(None), |prompt| {
            type_first_prompt(engine, id, pane_id, kind, &name, prompt)
        }) {
            Launch::Started(_) => Launch::Started(profile),
            Launch::Waiting(_) => Launch::Waiting(profile),
            other => other,
        },
        Err(StartError::Engine(EngineError::Answer(message))) => {
            Launch::Unknown(AgentFailure::with_detail(
                "agent_start.unconfirmed",
                format!("The engine answered the agent start in an unexpected shape ({message})"),
            ))
        }
        Err(StartError::NotStarted { reason, detail }) => {
            Launch::Failed(AgentFailure::with_detail(reason, detail))
        }
        // The screen's last line is the operator's terminal content: the
        // screen quotes it, and no log keeps it.
        Err(StartError::ShellStarting { screen: line, .. }) => Launch::Failed(AgentFailure {
            reason: crate::agent_start::SHELL_STARTING_REASON.to_owned(),
            detail: None,
            line,
        }),
        // Hide's own check refused in the engine's place, before the engine was asked.
        Err(StartError::Engine(EngineError::Refused { code, message }))
            if message == crate::live::SESSION_CHANGED =>
        {
            Launch::Failed(AgentFailure::reason(code))
        }
        // A profile's program that did not start fails the task by the
        // profile's own reason, as a profile refused before typing does; one
        // whose start is not known may run.
        Err(StartError::Engine(EngineError::Refused { code, message }))
            if code == crate::launch::PROFILE_REFUSED =>
        {
            Launch::Failed(AgentFailure::with_detail(code, message))
        }
        Err(StartError::Engine(EngineError::Refused { code, message }))
            if code == crate::launch::PROFILE_UNCONFIRMED =>
        {
            Launch::Unknown(AgentFailure::with_detail(code, message))
        }
        Err(StartError::Engine(EngineError::Refused { code, message })) => {
            Launch::Failed(AgentFailure::with_detail(
                "agent_start.refused_by_engine",
                format!("{code}: {message}"),
            ))
        }
        Err(StartError::Engine(error)) => Launch::Unknown(AgentFailure::with_detail(
            "agent_start.unconfirmed",
            format!("The engine did not confirm the agent start ({error})"),
        )),
    }
}

/// Types a started agent's first prompt once its screen takes input, the
/// typed rung's one typing (`ladder::deliver`). A task start has no retype
/// and no notice: the operator is looking at the tab they opened. An agent
/// still running that took no input in time (a question on its screen, such
/// as its folder trust question, or a screen not drawn yet), or whose screen
/// refused the typing before anything was typed, leaves the prompt to wait
/// in the pane's line (`Launch::Waiting`), which types it at the agent's
/// rest. An agent that ended, an engine that could not be read, and a typing
/// whose answer was lost and may have landed are told on the task's surface,
/// which asks the operator to look before typing it, with nothing started
/// again, since the agent runs (`agent_start.prompt_not_typed`).
fn type_first_prompt(
    engine: &dyn Engine,
    id: u64,
    pane_id: &str,
    kind: &str,
    name: &str,
    prompt: &str,
) -> Launch {
    use crate::delivery::ladder::{self, Delivered, InputTarget, NotReady};
    let failed = |detail: String| {
        crate::diagnostic!(json!({
            "component": "task_operation", "kind": "agent.prompt_not_typed", "id": id,
            "pane_id": pane_id, "agent_kind": kind, "detail": detail,
        }));
        Launch::Unknown(AgentFailure::with_detail(
            "agent_start.prompt_not_typed",
            format!(
                "The agent started, but Hide could not confirm its first prompt was typed ({detail})"
            ),
        ))
    };
    let waiting = |detail: &str| {
        crate::diagnostic!(json!({
            "component": "task_operation", "kind": "agent.prompt_waiting", "id": id,
            "pane_id": pane_id, "agent_kind": kind, "detail": detail,
        }));
        Launch::Waiting(None)
    };
    match ladder::ready(engine, pane_id, name, crate::coordination::BRIEF_READY_WAIT) {
        Ok(()) => {}
        Err(not @ (NotReady::Asking(..) | NotReady::Late(_))) => return waiting(&not.detail()),
        Err(not) => return failed(not.detail()),
    }
    let target = InputTarget {
        kind: kind.to_owned(),
        pane_id: pane_id.to_owned(),
        raw_pane_id: pane_id.to_owned(),
    };
    match ladder::deliver(engine, &target, prompt) {
        Delivered::Sent(_) => Launch::Started(None),
        Delivered::NotYet(cause) => waiting(cause),
        Delivered::Lost(cause) => failed(cause.to_owned()),
    }
}

pub fn spawn_checkout_tab_create(
    target: TabTarget,
    request: CheckoutTabRequest,
) -> Result<(), String> {
    thread::Builder::new()
        .name("hide-core-checkout-tab-create".into())
        .spawn(move || open_tab_and_start_agent(&target, &request))
        .map(|_| ())
        .map_err(|error| format!("checkout tab worker could not be started: {error}"))
}

pub(crate) fn spawn_targeted_checkout_start(
    target: TabTarget,
    request: CheckoutTabRequest,
    saved: std::sync::mpsc::Receiver<Result<(), String>>,
) -> Result<(), String> {
    thread::Builder::new()
        .name("hide-core-checkout-tab-create".into())
        .spawn(move || {
            let result = saved
                .recv_timeout(Duration::from_secs(10))
                .map_err(|_| "agent_start.not_saved".to_owned())
                .and_then(|result| result)
                .and_then(|()| target.check_current(request.id));
            if let Err(message) = result {
                if let Some(runtime) = target.runtime.upgrade()
                    && let Ok(mut runtime) = runtime.lock()
                {
                    runtime.group_start_failed(
                        request.id,
                        request
                            .start
                            .as_ref()
                            .is_some_and(|start| start.recovery_only),
                    );
                    runtime.ingest_task_operation_result(request.id, Err(message.into()));
                }
                target.notifier.notify();
                return;
            }
            open_tab_and_start_agent(&target, &request);
        })
        .map(|_| ())
        .map_err(|_| "task_operation.worker_unavailable".into())
}

/// Opens the task's tab, publishes it, then starts the task's agent in it.
/// The tab's shell is started with Hide's shell integration, written by the
/// node of the machine that runs it (`agent_start::shell_environment`).
fn open_tab_and_start_agent(target: &TabTarget, request: &CheckoutTabRequest) {
    let node = target
        .runtime
        .upgrade()
        .and_then(|runtime| task_pane_node(&runtime, request.id).ok());
    let geometry = target.acquire_start_geometry(request);
    let lease = geometry.as_ref().ok().and_then(|lease| lease.as_deref());
    let current_geometry = || target.check_start_geometry(request.id, lease);
    let launch = if request
        .start
        .as_ref()
        .is_some_and(|start| start.confirm_only)
    {
        None
    } else {
        crate::agent_start::shell_launch(
            node.as_deref(),
            &format!("hide-core:task:{}:tab", request.id),
        )
    };
    let result: Result<WorktreeTaskOutcome, ControlFailure> = (|| {
        geometry
            .as_ref()
            .map_err(|message| ControlFailure::Definite(message.clone()))?;
        current_geometry()?;
        if let Some(node) = node.as_deref() {
            folder_present(node, request)?;
        }
        settle_task_session_profile(target, request)?;
        if let Some(scope) = request.resume_scope.as_ref() {
            target.check_current(request.id)?;
            let runtime = target
                .runtime
                .upgrade()
                .ok_or_else(|| "runtime stopped".to_owned())?;
            let kind = request
                .agent_kind
                .as_deref()
                .ok_or_else(|| "session_resume_agent_required".to_owned())?;
            let node = task_session_node(&runtime, request.id, kind)?;
            let account = runtime
                .lock()
                .map_err(|_| TASK_GONE.to_owned())?
                .task_agent_account(request.id, kind)
                .map_err(str::to_owned)?;
            crate::live::confirm_session_launch(
                node.as_ref(),
                kind,
                &account,
                &scope.id,
                Some(&scope.cwd),
                request.resume_reference.as_ref(),
            )?;
            if !Arc::ptr_eq(&node, &task_session_node(&runtime, request.id, kind)?) {
                return Err(ControlFailure::Definite(
                    "session_resume_reader_changed".into(),
                ));
            }
            target.check_current(request.id)?;
            let current = || {
                target.check_current(request.id)?;
                if !Arc::ptr_eq(&node, &task_session_node(&runtime, request.id, kind)?) {
                    return Err("session_resume_reader_changed".into());
                }
                Ok(())
            };
            let engine = current_session(target.engine.as_ref(), &current);
            return create_checked_checkout_tab(
                target,
                engine.as_ref(),
                request,
                launch.as_ref(),
                &current_geometry,
            );
        }
        let engine = current_session(target.engine.as_ref(), &current_geometry);
        if request.start.is_some() {
            if node.is_none() {
                return Err(ControlFailure::Definite(
                    "agent_start.terminal_unchecked".into(),
                ));
            }
            create_checked_checkout_tab(
                target,
                engine.as_ref(),
                request,
                launch.as_ref(),
                &current_geometry,
            )
        } else {
            create_checkout_tab(engine.as_ref(), request, launch.as_ref())
        }
    })();
    let Some(runtime) = target.runtime.upgrade() else {
        return;
    };
    let saved = if let Ok(mut guard) = runtime.lock() {
        // The server can be replaced while its creation answer is returning.
        // Admit that answer and its focus under the same current-control check.
        let result = result.and_then(|outcome| {
            target
                .check_current_in(&guard, request.id)
                .map(|()| outcome)
                .map_err(ControlFailure::Ambiguous)
        });
        if let Some(lease) = lease {
            guard.finish_checkout_start_geometry(
                request.id,
                lease,
                result
                    .as_ref()
                    .map(|_| ())
                    .map_err(|failure| failure.message().to_owned()),
            );
        }
        if let Err(failure) = &result {
            // A confirmation's own failure says nothing of the original
            // start, which stays pending, unless it proved nothing was ever
            // launched for it.
            guard.group_start_failed(
                request.id,
                failure.is_ambiguous()
                    || (!failure.never_created()
                        && request
                            .start
                            .as_ref()
                            .is_some_and(|start| start.recovery_only)),
            );
        }
        guard.ingest_task_operation_result(
            request.id,
            result.map_err(|failure| TaskFailure::from(failure.message().to_owned())),
        );
        if request
            .start
            .as_ref()
            .is_some_and(|start| start.agent_already_attempted || start.confirm_only)
        {
            None
        } else {
            guard.group_agent_start_save(request.id)
        }
    } else {
        return;
    };
    drop(runtime);
    target.notifier.notify();
    if request
        .start
        .as_ref()
        .is_some_and(|start| start.agent_already_attempted || start.confirm_only)
    {
        if let Some(runtime) = target.runtime.upgrade()
            && let Ok(mut runtime) = runtime.lock()
        {
            let outcome = match request
                .start
                .as_ref()
                .and_then(|start| start.agent_phase.as_deref())
            {
                Some("started") => TaskAgentOutcome::Started(None),
                Some("failed") | None => {
                    TaskAgentOutcome::Failed(AgentFailure::reason("agent_start.pane_restored"))
                }
                _ => TaskAgentOutcome::Unknown(AgentFailure::reason(
                    "agent_start.pane_restored_unconfirmed",
                )),
            };
            runtime.ingest_task_agent_result(request.id, outcome);
        }
        target.notifier.notify();
        return;
    }
    if let Some(saved) = saved {
        let saved = saved
            .recv_timeout(Duration::from_secs(10))
            .ok()
            .and_then(Result::ok)
            .is_some();
        if !saved {
            if let Some(runtime) = target.runtime.upgrade()
                && let Ok(mut runtime) = runtime.lock()
            {
                runtime.ingest_task_agent_result(
                    request.id,
                    TaskAgentOutcome::Failed(AgentFailure::reason("agent_start.not_saved")),
                );
            }
            target.notifier.notify();
            return;
        }
    }
    start_task_agent(
        &target.engine,
        &target.runtime,
        &target.notifier,
        target.agent_node.as_deref(),
        request.id,
        &|| target.check_current(request.id),
    );
}

fn create_checked_checkout_tab(
    target: &TabTarget,
    engine: &dyn Engine,
    request: &CheckoutTabRequest,
    launch: Option<&hide_node_link::protocol::ShellLaunch>,
    check: &dyn Fn() -> Result<(), String>,
) -> Result<WorktreeTaskOutcome, ControlFailure> {
    if request.start.is_none() {
        return create_checkout_tab(engine, request, launch);
    }
    crate::checkout_start::run(
        &crate::checkout_start::Control {
            engine,
            check,
            save: &|effect| target.save_start_effect(request.id, effect),
        },
        request,
        launch,
    )
}

/// A tab asked for a folder inside its checkout opens there or not at all:
/// a conversation whose folder was removed since is refused with that
/// reason, as a wake is, and never started somewhere it was not. Asked of
/// the node of the machine that runs the tab, off the lock.
fn folder_present(
    node: &dyn crate::node_access::NodeLink,
    request: &CheckoutTabRequest,
) -> Result<(), String> {
    if request.cwd != request.checkout_path && !crate::node_access::is_directory(node, &request.cwd)
    {
        return Err("agent_start.folder_missing".to_owned());
    }
    Ok(())
}

fn task_session_node(
    runtime: &Arc<Mutex<Runtime>>,
    id: u64,
    kind: &str,
) -> Result<Arc<dyn crate::node_access::NodeLink>, String> {
    let mut runtime = runtime.lock().map_err(|_| TASK_GONE)?;
    let operation = runtime
        .snapshot()
        .task_operation
        .as_ref()
        .filter(|operation| operation.id == id)
        .ok_or(TASK_GONE)?;
    if operation.agent_kind.as_deref() != Some(kind) {
        return Err("session_resume_intent_changed".into());
    }
    task_node(&mut runtime, id)
}

/// Gives task `id`, a resume that names no account
/// (`TaskAgentLaunch::profile_from_session`), the profile of the account
/// the machine that holds its session says holds it
/// ([`crate::launch::session_account`], [`Runtime::settle_session_profile`]),
/// before its tab is made; the machine's answer is waited for with the
/// runtime lock released, and the task is checked current after it.
fn settle_task_session_profile(
    target: &TabTarget,
    request: &CheckoutTabRequest,
) -> Result<(), ControlFailure> {
    let runtime = target
        .runtime
        .upgrade()
        .ok_or_else(|| "runtime stopped".to_owned())?;
    let Some(reference) = runtime
        .lock()
        .map_err(|_| TASK_GONE.to_owned())?
        .task_profile_from_session(request.id)
    else {
        return Ok(());
    };
    let kind = request
        .agent_kind
        .as_deref()
        .ok_or_else(|| "session_resume_agent_required".to_owned())?;
    let node = task_session_node(&runtime, request.id, kind)?;
    let account = crate::launch::session_account(node.as_ref(), kind, &reference)
        .map_err(|refusal| ControlFailure::Definite(refusal.code.to_owned()))?;
    target.check_current(request.id)?;
    if !Arc::ptr_eq(&node, &task_session_node(&runtime, request.id, kind)?) {
        return Err(ControlFailure::Definite(
            "session_resume_reader_changed".into(),
        ));
    }
    runtime
        .lock()
        .map_err(|_| TASK_GONE.to_owned())?
        .settle_session_profile(request.id, kind, &account)
        .map_err(|code| ControlFailure::Definite(code.to_owned()))?;
    Ok(())
}

/// The node of the machine that runs task `id`'s pane.
fn task_pane_node(
    runtime: &Arc<Mutex<Runtime>>,
    id: u64,
) -> Result<Arc<dyn crate::node_access::NodeLink>, String> {
    let mut runtime = runtime.lock().map_err(|_| TASK_GONE)?;
    task_node(&mut runtime, id)
}

/// The reason a start worker gives when its runtime stopped or another task
/// took the slot: no screen is left to read it, and the plain "the agent did
/// not start" is what one would show.
const TASK_GONE: &str = "agent_start.failed";

fn task_node(
    runtime: &mut Runtime,
    id: u64,
) -> Result<Arc<dyn crate::node_access::NodeLink>, String> {
    let operation = runtime
        .snapshot()
        .task_operation
        .as_ref()
        .filter(|operation| operation.id == id)
        .ok_or(TASK_GONE)?;
    let device = operation
        .device_id
        .clone()
        .unwrap_or_else(|| runtime.node().as_str().into());
    // The helper's own words name its state, for the log; the start names
    // the device as unreachable.
    runtime.node_link(&device).map_err(|message| {
        crate::diagnostic!(serde_json::json!({
            "component": "task_operation",
            "kind": "agent.node_unavailable",
            "id": id,
            "device_id": device,
            "message": message,
        }));
        "agent_start.terminal_device_unavailable".to_owned()
    })
}

/// How long the helper may take to retire the old Home: one stat per entry its
/// marker lists, at most a search of the agents' session stores, and the
/// folder.
const HOME_RETIRE_TIMEOUT: Duration = Duration::from_secs(30);

/// Asks a device's helper to retire its old Home (PRD retire-hide-home D-03),
/// off the runtime lock; the answer is the registration's to settle.
pub fn spawn_home_retire(
    runtime: Weak<Mutex<Runtime>>,
    notifier: crate::handle::ChangeNotifier,
    device_id: String,
    keep_empty: bool,
    settle: bool,
    host: Arc<dyn crate::node_access::NodeLink>,
) -> Result<(), String> {
    thread::Builder::new()
        .name("hide-core-home-retire".into())
        .spawn(move || {
            let retired: Result<hide_node_link::home::HomeRetired, _> = crate::node_access::call_as(
                host.as_ref(),
                hide_node_link::protocol::Call::HomeRetire { keep_empty, settle },
                HOME_RETIRE_TIMEOUT,
            );
            if let Some(runtime) = runtime.upgrade()
                && let Ok(mut guard) = runtime.lock()
            {
                guard.ingest_home_retired(&device_id, settle, retired);
                drop(guard);
                notifier.notify();
            }
        })
        .map(|_| ())
        .map_err(|error| format!("Home retire worker could not be started: {error}"))
}

fn create_checkout_tab(
    engine: &dyn Engine,
    request: &CheckoutTabRequest,
    launch: Option<&hide_node_link::protocol::ShellLaunch>,
) -> Result<WorktreeTaskOutcome, ControlFailure> {
    let env = launch.map(|launch| launch.env.clone()).unwrap_or_default();
    let command = launch.map(|launch| launch.command.as_slice());
    let tab = match &request.host {
        crate::checkout_owner::TabHost::Workspace(workspace_id) => create_tab_in(
            engine,
            workspace_id,
            &request.cwd,
            &request.label,
            request.focus,
            env,
            command,
        ),
        crate::checkout_owner::TabHost::Open(owner) => open_owner_tab(
            engine,
            owner,
            &request.cwd,
            &request.label,
            request.focus,
            env,
            command,
        ),
    }?;
    // A tab that does not run the launch (the engine's own shell, or no launch
    // for this shell) gives no mark.
    let shell = crate::agent_start::ShellStart::of_tab(tab.launched, launch);
    Ok(WorktreeTaskOutcome {
        path: request.checkout_path.clone(),
        pane_id: tab.pane_id,
        created_tab_id: Some(tab.tab_id),
        purpose_error: None,
        unconfirmed_purpose_token: None,
        issue_error: None,
        shell,
    })
}

pub fn spawn_branch_migration(
    context: LiveContext,
    host: Arc<dyn crate::node_access::NodeLink>,
    request: WorktreeTaskRequest,
) -> Result<(), String> {
    thread::Builder::new()
        .name("hide-core-branch-migrate".into())
        .spawn(move || {
            let runner = NodeGit(host.as_ref());
            let result = migrate_branch(context.engine.as_ref(), host.as_ref(), &runner, &request);
            if let Some(runtime) = context.runtime.upgrade() {
                if let Ok(mut guard) = runtime.lock() {
                    guard.ingest_task_operation_result(
                        request.id,
                        result.map_err(TaskFailure::from),
                    );
                } else {
                    return;
                }
                context.notifier.notify();
            }
        })
        .map(|_| ())
        .map_err(|error| format!("branch migration worker could not be started: {error}"))
}

fn create_worktree(
    engine: &dyn Engine,
    host: &dyn crate::node_access::NodeLink,
    local: bool,
    request: &WorktreeTaskRequest,
) -> Result<WorktreeTaskOutcome, String> {
    create_worktree_observing_purpose(engine, host, local, request, |_, _| {})
}

fn create_worktree_observing_purpose(
    engine: &dyn Engine,
    host: &dyn crate::node_access::NodeLink,
    local: bool,
    request: &WorktreeTaskRequest,
    on_purpose_write: impl FnOnce(&str, &str),
) -> Result<WorktreeTaskOutcome, String> {
    let created = engine
        .create_worktree(
            CONTROL_WAIT,
            &request.repository_root,
            &request.branch,
            request.base_branch.as_deref(),
            None,
            None,
            request.focus,
        )
        .map_err(|error| match error {
            EngineError::Request(message) | EngineError::Answer(message) => message,
            error => format!("create worktree: worktree.create failed: {error}"),
        })?;
    // The folder is on the repository's host, which answers for it. A host
    // that cannot answer leaves the worktree as created and says so, rather
    // than rolling back what may be a good worktree (B27).
    let unverified = |error: String| {
        format!(
            "The worktree was created at {} but its host could not confirm it ({error}); it was kept and no agent was started in it. Once its host answers it is listed under its project, where you can start the agent in its pane or delete the worktree; creating it again is refused because its branch is in use",
            created.path
        )
    };
    let created_real = host_directory(host, &created.path).map_err(unverified)?;
    let path_exists = created_real.is_some();
    let listed = match engine.worktree_path(CONTROL_WAIT, &request.repository_root, &request.branch)
    {
        Err(EngineError::Request(message)) => return Err(message),
        listed => listed.map_err(failed("worktree.list")),
    };
    let identity_matches = created.branch.as_deref() == Some(request.branch.as_str())
        && path_exists
        && listed
            .as_ref()
            .ok()
            .and_then(|path| path.as_deref())
            .map(|path| host_directory(host, path).map(|real| (path, real)))
            .transpose()
            .map_err(unverified)?
            .is_some_and(|(_, real)| created_real.is_some() && real == created_real);
    if identity_matches {
        // An agent's start is typed into the worktree's first tab, so that tab
        // is replaced by one running the account's shell with Hide's
        // integration, as a spawn's is: the start then waits for that shell's
        // first prompt, never typing into a question its startup files ask.
        // The repository's host runs the pane and writes the integration.
        let launch = request.agent_kind.as_ref().and_then(|_| {
            crate::agent_start::shell_launch(
                Some(host),
                &format!("hide-core:task:{}:worktree", request.id),
            )
        });
        let tab = replace_tab(
            engine,
            OwnedTab {
                initial_label: Some(created.tab_label.clone()),
                workspace_id: created.workspace_id.clone(),
                tab_id: created.tab_id.clone(),
                pane_id: created.pane_id.clone(),
                launched: false,
            },
            &created.path,
            &created.tab_label,
            request.focus,
            launch
                .as_ref()
                .map(|launch| launch.env.clone())
                .unwrap_or_default(),
            launch.as_ref().map(|launch| launch.command.as_slice()),
        );
        let purpose_failure = request.purpose.as_ref().and_then(|purpose| {
            on_purpose_write(&created.path, purpose);
            let git = NodeGit(host);
            let purpose_request = PurposeTaskRequest {
                id: request.id,
                checkout_id: String::new(),
                repository_root: request.repository_root.clone(),
                // A device's purpose lives in its engine metadata only; the
                // branch description mirror is this machine's (B30).
                branch: local.then(|| request.branch.clone()),
                session_workspace_id: Some(created.workspace_id.clone()),
                purpose: purpose.clone(),
            };
            write_created_purpose(engine, &git, &purpose_request)
        });
        // The issue link is a convenience on top of a good worktree: a
        // failure to write it is reported, never a failed creation.
        let issue_error = request.issue.as_ref().and_then(|issue| {
            let issue_request = PurposeTaskRequest {
                id: request.id,
                checkout_id: String::new(),
                repository_root: request.repository_root.clone(),
                branch: Some(request.branch.clone()),
                session_workspace_id: Some(created.workspace_id.clone()),
                purpose: issue.clone(),
            };
            write_issue_metadata(engine, &NodeGit(host), &issue_request, None)
                .err()
                .map(|failure| failure.detail)
        });
        return Ok(WorktreeTaskOutcome {
            path: created.path,
            pane_id: tab.pane_id,
            created_tab_id: Some(tab.tab_id),
            issue_error,
            purpose_error: purpose_failure
                .as_ref()
                .map(|failure| failure.detail.clone()),
            unconfirmed_purpose_token: purpose_failure
                .and_then(|failure| failure.unconfirmed_token),
            shell: crate::agent_start::ShellStart::of_tab(tab.launched, launch.as_ref()),
        });
    }

    let reason = if created.branch.as_deref() != Some(request.branch.as_str()) {
        format!(
            "created branch mismatch: requested {}, the engine returned {}",
            request.branch,
            created.branch.as_deref().unwrap_or("detached")
        )
    } else if !path_exists {
        format!("created path is missing on disk: {}", created.path)
    } else {
        let detail = match &listed {
            Ok(Some(path)) => format!("The engine listed the branch at {path}"),
            Ok(None) => "The engine did not list the created branch".to_owned(),
            Err(error) => error.clone(),
        };
        format!(
            "created worktree is absent from the engine's worktree list: {}",
            detail
        )
    };
    match engine.remove_worktree(CONTROL_WAIT, &created.workspace_id) {
        Ok(()) => {}
        Err(EngineError::Request(message)) => return Err(message),
        Err(error) => {
            return Err(format!(
                "{reason}; rollback failed: {}",
                error.within("worktree.remove failed")
            ));
        }
    }
    let still_listed =
        match engine.worktree_path(CONTROL_WAIT, &request.repository_root, &request.branch) {
            Err(EngineError::Request(message)) => return Err(message),
            listed => listed.map(|path| path.is_some()).unwrap_or(true),
        };
    let residue = host_directory(host, &created.path);
    if let Err(error) = &residue {
        return Err(format!(
            "{reason}; the rollback could not be confirmed on the host ({error})"
        ));
    }
    if residue.is_ok_and(|real| real.is_some()) || still_listed {
        return Err(format!(
            "{reason}; rollback left residue at {} or in the engine's worktree list",
            created.path
        ));
    }
    Err(format!("{reason}; the created worktree was rolled back"))
}

trait GitCommands {
    fn run(&self, cwd: &str, command: GitCommand) -> Result<String, String>;
}

/// The git of the node that holds the repository.
struct NodeGit<'a>(&'a dyn crate::node_access::NodeLink);

impl GitCommands for NodeGit<'_> {
    fn run(&self, cwd: &str, command: GitCommand) -> Result<String, String> {
        crate::node_access::call_as(
            self.0,
            Call::Git {
                root: cwd.to_owned(),
                command,
            },
            GIT_TIMEOUT,
        )
        .map_err(|error| error.to_string())
    }
}

/// A device checkout keeps its purpose in the engine's metadata only; the branch
/// description mirror is this machine's (B30), so a device write never asks
/// for git.
struct EngineOnly;

impl GitCommands for EngineOnly {
    fn run(&self, _cwd: &str, _command: GitCommand) -> Result<String, String> {
        Err("A device checkout keeps its purpose in the engine only".to_owned())
    }
}

/// `hide checkout purpose`'s write: the one the checkout row's Set purpose
/// makes, on the caller's task, with this machine's node for its Git or none
/// for a device checkout. Whether the engine's token was written; a branch
/// description that failed after the token was written is logged, since the
/// purpose shows.
pub(crate) fn write_checkout_purpose(
    engine: &dyn Engine,
    node: Option<&dyn crate::node_access::NodeLink>,
    request: &PurposeTaskRequest,
) -> Result<bool, String> {
    let outcome = match node {
        Some(node) => write_purpose(engine, &NodeGit(node), request),
        None => write_purpose(engine, &EngineOnly, request),
    }?;
    match outcome {
        PurposeTaskOutcome::Saved { token_written, .. } => Ok(token_written),
        PurposeTaskOutcome::GitFailed {
            token_written: true,
            detail,
            ..
        } => {
            crate::diagnostic!(serde_json::json!({
                "component": "checkout_purpose",
                "kind": "checkout_purpose.git_failed_saved",
                "checkout_id": request.checkout_id,
                "message": detail,
            }));
            Ok(true)
        }
        PurposeTaskOutcome::GitFailed { detail, .. } => Err(detail),
    }
}

fn write_purpose(
    engine: &dyn Engine,
    git: &dyn GitCommands,
    request: &PurposeTaskRequest,
) -> Result<PurposeTaskOutcome, String> {
    write_workspace_metadata(
        engine,
        git,
        request,
        "purpose",
        BranchConfigKey::Description,
    )
}

fn write_workspace_metadata(
    engine: &dyn Engine,
    git: &dyn GitCommands,
    request: &PurposeTaskRequest,
    token: &str,
    config_key: BranchConfigKey,
) -> Result<PurposeTaskOutcome, String> {
    let purpose = request.purpose.trim().to_owned();
    if purpose.chars().count() > 80 {
        return Err("Purpose must be 80 characters or fewer".to_owned());
    }
    if purpose.contains(['\n', '\r']) {
        return Err("Purpose must be one line".to_owned());
    }
    let token_written = request.session_workspace_id.is_some();
    if let Some(workspace_id) = request.session_workspace_id.as_deref() {
        engine
            .report_workspace_token(
                CONTROL_WAIT,
                workspace_id,
                token,
                (!purpose.is_empty()).then_some(purpose.as_str()),
            )
            .map_err(|error| match error {
                EngineError::Request(message) => message,
                error => format!("workspace purpose: workspace.report_metadata failed: {error}"),
            })?;
    }
    let Some(branch) = request.branch.as_deref() else {
        return Ok(PurposeTaskOutcome::Saved {
            purpose,
            token_written,
        });
    };
    let branch = branch.to_owned();
    let command = if purpose.is_empty() {
        GitCommand::UnsetBranchConfig {
            branch,
            key: config_key,
        }
    } else {
        GitCommand::SetBranchConfig {
            branch,
            key: config_key,
            value: purpose.clone(),
        }
    };
    let git_result = git.run(&request.repository_root, command).map(|_| ());
    match git_result {
        Ok(()) => Ok(PurposeTaskOutcome::Saved {
            purpose,
            token_written,
        }),
        Err(detail) => Ok(PurposeTaskOutcome::GitFailed {
            purpose,
            token_written,
            detail,
        }),
    }
}

/// Creation closes its sheet after the worktree exists, even when purpose
/// persistence fails. Compensate a token-first partial save so the new row
/// shows its fallback instead of claiming a purpose Git did not preserve.
#[derive(Clone, Debug, Eq, PartialEq)]
struct CreatedPurposeFailure {
    detail: String,
    unconfirmed_token: Option<String>,
}

fn write_created_purpose(
    engine: &dyn Engine,
    git: &dyn GitCommands,
    request: &PurposeTaskRequest,
) -> Option<CreatedPurposeFailure> {
    match write_purpose(engine, git, request) {
        Ok(PurposeTaskOutcome::Saved { .. }) => None,
        Ok(PurposeTaskOutcome::GitFailed {
            purpose,
            token_written: true,
            detail,
            ..
        }) => {
            let cleanup = request.session_workspace_id.as_deref().map(|workspace_id| {
                engine
                    .report_workspace_token(CONTROL_WAIT, workspace_id, "purpose", None)
                    .map_err(failed("workspace.report_metadata"))
            });
            match cleanup {
                Some(Ok(())) | None => Some(CreatedPurposeFailure {
                    detail,
                    unconfirmed_token: None,
                }),
                Some(Err(cleanup_error)) => Some(CreatedPurposeFailure {
                    detail: format!("{detail}; engine token cleanup failed: {cleanup_error}"),
                    unconfirmed_token: Some(purpose),
                }),
            }
        }
        Ok(PurposeTaskOutcome::GitFailed { detail, .. }) | Err(detail) => {
            Some(CreatedPurposeFailure {
                detail,
                unconfirmed_token: None,
            })
        }
    }
}

fn migrate_branch(
    engine: &dyn Engine,
    host: &dyn crate::node_access::NodeLink,
    git: &dyn GitCommands,
    request: &WorktreeTaskRequest,
) -> Result<WorktreeTaskOutcome, String> {
    let status = git.run(&request.repository_root, GitCommand::Status)?;
    if !status.is_empty() {
        return Err(
            "preflight: commit or discard uncommitted changes before moving the branch".into(),
        );
    }
    let original = git.run(&request.repository_root, GitCommand::CurrentBranch)?;
    let Some(base) = request.base_branch.as_deref() else {
        return Err("preflight: the project base branch is unknown".into());
    };
    if original == base {
        return Err(format!("preflight: the main worktree is already on {base}"));
    }
    git.run(
        &request.repository_root,
        GitCommand::Checkout {
            branch: base.to_owned(),
        },
    )
    .map_err(|error| format!("checkout base branch: {error}"))?;

    let create_request = WorktreeTaskRequest {
        branch: original.clone(),
        focus: false,
        purpose: None,
        issue: None,
        ..request.clone()
    };
    match create_worktree(engine, host, true, &create_request) {
        Ok(outcome) => Ok(outcome),
        Err(create_error) => match git.run(
            &request.repository_root,
            GitCommand::Checkout {
                branch: original.clone(),
            },
        ) {
            Ok(_) => Err(format!(
                "create worktree: {create_error}; restored the main worktree to {original}"
            )),
            Err(restore_error) => {
                let current = git
                    .run(&request.repository_root, GitCommand::CurrentBranch)
                    .unwrap_or_else(|_| "an unknown branch".into());
                Err(format!(
                    "restore original branch: {restore_error}. The main worktree is now on {current}. After resolving the Git error, open the repository at {} and check out {original}.",
                    request.repository_root
                ))
            }
        },
    }
}

fn trace(_path: &str, pane_ids: &[String], stage: &str, error: Option<&str>) {
    crate::diagnostic!(
        json!({"event":"worktree.control", "pane_ids":pane_ids, "stage":stage, "failed":error.is_some()})
    );
}

/// Whether closing waits for the processes of the panes it closes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ProcessWait {
    /// Until every shell and foreground process the panes held has ended.
    ForEnd,
    /// The engine's own confirmation is enough.
    Skip,
}

impl ProcessWait {
    /// A running process holds its working folder only on Windows, and its pid
    /// means something only on the machine that runs it, so only a folder on
    /// this Windows machine is waited for; the cost elsewhere is a deletion
    /// that fails for a process that could not have blocked it.
    pub(crate) fn for_folder_removal(local: bool) -> Self {
        if local && cfg!(windows) {
            Self::ForEnd
        } else {
            Self::Skip
        }
    }
}

/// A process of a pane, identified by its pid and start so a pid the system
/// hands to another process later is not mistaken for it, and named by its
/// program so a failure tells the operator which one to end.
struct PaneProcess {
    pid: u32,
    started: u64,
    name: String,
}

/// What `node`'s kernel says about each of `pids`, in order.
fn process_starts(
    node: &dyn crate::node_access::NodeLink,
    pids: Vec<u32>,
) -> Result<Vec<ProcessStart>, String> {
    let asked = pids.len();
    let starts: Vec<ProcessStart> =
        crate::node_access::call_as(node, Call::ProcessStarts { pids }, PROCESS_READ_TIMEOUT)
            .map_err(|error| format!("the pane processes could not be read: {error}"))?;
    if starts.len() != asked {
        return Err(format!(
            "the pane processes could not be read: {asked} asked, {} answered",
            starts.len()
        ));
    }
    Ok(starts)
}

/// The processes of `pane_id`: the shell and foreground processes the engine
/// reports, and every process under the shell, all read on `node`. The engine
/// reports no process between the two, and one can work in the same folder:
/// on Windows a pane's `cmd.exe` runs the agent through `powershell.exe`,
/// which outlived both reported processes in CI and held the worktree folder
/// (issue 707). A process that already ended is not listed: there is nothing
/// to wait for.
fn pane_processes(
    engine: &dyn Engine,
    node: &dyn crate::node_access::NodeLink,
    pane_id: &str,
) -> Result<Vec<PaneProcess>, String> {
    let group = engine
        .pane_processes(CONTROL_WAIT, pane_id)
        .map_err(failed("pane.process_info"))?;
    // Pid 0 and 1 are the system's, never a pane's.
    let shell = group.shell_pid.filter(|pid| *pid > 1);
    let under_shell = match shell {
        Some(shell) => crate::node_access::call_as::<Vec<u32>>(
            node,
            Call::ProcessDescendants { pid: shell },
            PROCESS_READ_TIMEOUT,
        )
        .map_err(|error| format!("the processes under shell {shell} could not be read: {error}"))?,
        None => Vec::new(),
    };
    let mut pids: Vec<u32> = shell
        .into_iter()
        .chain(group.foreground_pids)
        .chain(under_shell)
        .filter(|pid| *pid > 1)
        .collect();
    pids.sort_unstable();
    pids.dedup();
    let mut running = Vec::new();
    for (pid, start) in pids.clone().into_iter().zip(process_starts(node, pids)?) {
        match start {
            ProcessStart::Running { started, name } => {
                running.push(PaneProcess { pid, started, name });
            }
            ProcessStart::Gone => {}
            ProcessStart::Unreadable { reason } => return Err(reason),
        }
    }
    Ok(running)
}

/// Waits until none of `held` is running or `deadline` passes, checking once
/// more at the deadline, and names the processes still running when it does.
/// `pause` is how long it lets the processes go on, which a test replaces.
fn wait_for_processes_to_end(
    node: &dyn crate::node_access::NodeLink,
    held: &mut Vec<PaneProcess>,
    deadline: Instant,
    mut pause: impl FnMut(Duration),
) -> Result<(), CloseFailure> {
    loop {
        if !held.is_empty() {
            let starts = process_starts(node, held.iter().map(|process| process.pid).collect())?;
            let mut running = Vec::new();
            // Only a process that does not exist, or is another one now, has
            // ended; a process that cannot be read is not claimed to be gone.
            for (process, start) in held.drain(..).zip(starts) {
                match start {
                    // The program it runs now: one that started another
                    // since it was first read is named by what holds the
                    // folder.
                    ProcessStart::Running { started, name } if started == process.started => {
                        running.push(PaneProcess { name, ..process });
                    }
                    ProcessStart::Running { .. } | ProcessStart::Gone => {}
                    ProcessStart::Unreadable { reason } => return Err(reason.into()),
                }
            }
            *held = running;
        }
        if held.is_empty() {
            return Ok(());
        }
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            return Err(CloseFailure {
                message: format!(
                    "The engine closed the panes but their processes are still running ({}), so the folder may still be held",
                    held.iter()
                        .map(|process| format!("{} pid {}", process.name, process.pid))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                running: held
                    .iter()
                    .map(|process| crate::model::RunningProgram {
                        name: process.name.clone(),
                        pid: process.pid,
                    })
                    .collect(),
            });
        };
        pause(CONFIRM_POLL.min(left));
    }
}

/// Closes `pane_ids` and waits until the engine's snapshot lists none of them and
/// no pane at any of `paths`, and, when `wait` says so, until the processes the
/// panes held have ended, so the caller's next step cannot run beside a pane
/// that is still there. The engine confirms a pane closed before its shell or agent
/// has exited, and on Windows a process that is still ending holds its working
/// folder, so the folder cannot be moved or deleted until it is gone. A worktree
/// deletion and a reviewed cleanup share this one pane-closing path.
#[allow(clippy::disallowed_methods)] // a production wait, not test code
pub(crate) fn close_checkout_panes(
    engine: &dyn Engine,
    node: &dyn crate::node_access::NodeLink,
    paths: &[String],
    pane_ids: &[String],
    wait: ProcessWait,
    timeout: Duration,
) -> Result<(), String> {
    close_checkout_panes_checked(engine, node, paths, pane_ids, wait, timeout, &|_| Ok(()))
}

/// Why closing a checkout's panes failed: the programs still running in its
/// folder when that was why, and the sentence for the log.
#[derive(Debug)]
pub(crate) struct CloseFailure {
    pub running: Vec<crate::model::RunningProgram>,
    pub message: String,
}

impl From<String> for CloseFailure {
    fn from(message: String) -> Self {
        Self {
            running: Vec::new(),
            message,
        }
    }
}

impl From<&str> for CloseFailure {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

/// [`close_checkout_panes`] for a worktree deletion, which names the
/// programs still running in the folder.
#[allow(clippy::disallowed_methods)] // a production wait, not test code
pub(crate) fn close_checkout_panes_for_removal(
    engine: &dyn Engine,
    node: &dyn crate::node_access::NodeLink,
    paths: &[String],
    pane_ids: &[String],
    wait: ProcessWait,
    timeout: Duration,
) -> Result<(), CloseFailure> {
    close_checkout_panes_detailed(engine, node, paths, pane_ids, wait, timeout, &|_| Ok(()))
}

/// Recheck the execution on both sides of the actual close connection.
/// The engine closes one pane per call, so the check runs before each; every other close rule stays shared.
#[allow(clippy::disallowed_methods)] // a production wait, not test code
pub(crate) fn close_checkout_panes_checked(
    engine: &dyn Engine,
    node: &dyn crate::node_access::NodeLink,
    paths: &[String],
    pane_ids: &[String],
    wait: ProcessWait,
    timeout: Duration,
    before_close: &(dyn Fn(&str) -> Result<(), String> + Sync),
) -> Result<(), String> {
    close_checkout_panes_detailed(engine, node, paths, pane_ids, wait, timeout, before_close)
        .map_err(|failure| failure.message)
}

#[allow(clippy::disallowed_methods)] // a production wait, not test code
fn close_checkout_panes_detailed(
    engine: &dyn Engine,
    node: &dyn crate::node_access::NodeLink,
    paths: &[String],
    pane_ids: &[String],
    wait: ProcessWait,
    timeout: Duration,
    before_close: &(dyn Fn(&str) -> Result<(), String> + Sync),
) -> Result<(), CloseFailure> {
    let path = paths.join(",");
    let path = path.as_str();
    let result = (|| {
        // Read every pane's processes before closing any, so a pane that
        // cannot be read closes none.
        let mut held = Vec::new();
        if wait == ProcessWait::ForEnd {
            for pane_id in pane_ids {
                held.extend(pane_processes(engine, node, pane_id)?);
            }
        }
        for pane_id in pane_ids {
            let checked = engine.gated(crate::engine::Gate::new(
                || before_close(pane_id).map_err(EngineError::Transport),
                || {
                    before_close(pane_id).map_err(EngineError::Transport)?;
                    trace(path, std::slice::from_ref(pane_id), "close_requested", None);
                    Ok(())
                },
            ));
            checked
                .close_pane(Wait::Each(timeout), pane_id)
                .map_err(|error| error.to_string())?;
        }
        if pane_ids.is_empty() {
            return Ok(());
        }
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| {
                    format!(
                        "Timed out waiting for the engine to confirm closed panes: {}",
                        pane_ids.join(", ")
                    )
                })?;
            let panes = engine
                .pane_places(Wait::Each(remaining))
                .map_err(|error| error.within("session.snapshot close confirmation failed"))?;
            let (present, pane_at_checkout) = confirmation_state(&panes, paths);
            if pane_ids.iter().all(|id| !present.contains(id)) && !pane_at_checkout {
                // The engine has nothing more to say; only the processes remain.
                return wait_for_processes_to_end(node, &mut held, deadline, thread::sleep);
            }
            thread::sleep(CONFIRM_POLL.min(deadline.saturating_duration_since(Instant::now())));
        }
    })();
    trace(
        path,
        pane_ids,
        if result.is_ok() {
            "close_confirmed"
        } else {
            "close_failed"
        },
        result
            .as_ref()
            .err()
            .map(|failure| failure.message.as_str()),
    );
    result
}

fn confirmation_state(panes: &[crate::engine::PanePlace], paths: &[String]) -> (Vec<String>, bool) {
    let present = panes.iter().map(|pane| pane.pane_id.clone()).collect();
    let pane_at_checkout = panes.iter().any(|pane| {
        [&pane.cwd, &pane.foreground_cwd]
            .into_iter()
            .flatten()
            .any(|cwd| paths.iter().any(|path| path == cwd))
    });
    (present, pane_at_checkout)
}

fn open_worktree(
    engine: &dyn Engine,
    path: &str,
    repository_root: &str,
    pane_id: Option<&str>,
) -> Result<(), String> {
    let panes = pane_id.into_iter().map(str::to_owned).collect::<Vec<_>>();
    trace(path, &panes, "open_requested", None);
    let result = match pane_id {
        Some(id) => engine
            .focus_pane(CONTROL_WAIT, id)
            .map_err(failed("pane.focus")),
        // The open is asked only for its effect; its answer is not read.
        None => match engine.open_worktree(CONTROL_WAIT, path, repository_root, true) {
            Ok(_) | Err(EngineError::Answer(_)) => Ok(()),
            Err(error) => Err(error.within("worktree.open failed")),
        },
    };
    trace(
        path,
        &panes,
        if result.is_ok() {
            "open_completed"
        } else {
            "open_failed"
        },
        result.as_ref().err().map(String::as_str),
    );
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::fake::{FakeEngine, Reply, processes, refused, reply, session, unanswered};
    use hide_node_link::protocol::StartForm;
    use serde_json::Value;
    use std::collections::VecDeque;
    use std::process::Command;

    #[test]
    fn a_tab_whose_saved_folder_is_gone_is_refused_with_that_reason() {
        let checkout = tempfile::tempdir().unwrap();
        let inside = checkout.path().join("sub");
        std::fs::create_dir(&inside).unwrap();
        let request = |cwd: &std::path::Path| CheckoutTabRequest {
            start: None,
            id: 1,
            agent_kind: Some("claude".into()),
            checkout_path: checkout.path().display().to_string(),
            label: "resume".into(),
            host: crate::checkout_owner::TabHost::Workspace("w1".into()),
            resume_scope: None,
            resume_reference: None,
            focus: false,
            cwd: cwd.display().to_string(),
        };
        let node = hide_node::Local::of_process();
        assert_eq!(folder_present(&node, &request(&inside)), Ok(()));
        assert_eq!(folder_present(&node, &request(checkout.path())), Ok(()));
        let gone = checkout.path().join("removed");
        assert_eq!(
            folder_present(&node, &request(&gone)),
            Err("agent_start.folder_missing".to_owned())
        );
    }

    /// An engine that answers each call with the next queued answer, in
    /// order, and records every call.
    struct Server {
        fake: Arc<FakeEngine<'static>>,
        engine: crate::engine::SharedEngine,
        replies: Arc<Mutex<VecDeque<Reply>>>,
    }
    impl std::ops::Deref for Server {
        type Target = dyn Engine;
        fn deref(&self) -> &Self::Target {
            self.engine.as_ref()
        }
    }
    impl Server {
        /// Every call so far, as `{"method", "params"}`.
        fn requests(&self) -> Vec<Value> {
            self.fake
                .calls()
                .into_iter()
                .map(|(method, params)| json!({"method": method, "params": params}))
                .collect()
        }
    }
    fn server(replies: Vec<Reply>) -> Server {
        let replies = Arc::new(Mutex::new(replies.into_iter().collect::<VecDeque<_>>()));
        let queued = Arc::clone(&replies);
        let fake = FakeEngine::start(move |_, _| {
            queued
                .lock()
                .unwrap()
                .pop_front()
                .expect("unexpected request")
        });
        Server {
            engine: fake.engine(),
            fake,
            replies,
        }
    }

    fn ok() -> Reply {
        reply(())
    }
    fn snapshot(ids: &[&str]) -> Reply {
        reply(session(json!({
            "panes": ids.iter().map(|id| json!({"pane_id": id})).collect::<Vec<_>>()
        })))
    }
    fn worktree_created(path: &str, branch: &str) -> Reply {
        reply(crate::engine::CreatedWorktree {
            tab_label: "hide codex".into(),
            workspace_id: "w2".into(),
            tab_id: "w2:t1".into(),
            pane_id: "w2:p1".into(),
            path: path.into(),
            branch: Some(branch.into()),
        })
    }
    /// The worktree the engine lists for the requested branch, `feature`:
    /// `path` when the listed one is that branch, none otherwise.
    fn worktree_list(path: &str, branch: &str) -> Reply {
        reply((branch == "feature").then(|| path.to_owned()))
    }
    struct ScriptedGit {
        replies: Mutex<VecDeque<Result<String, String>>>,
        calls: Mutex<Vec<Vec<String>>>,
    }
    impl ScriptedGit {
        fn new(replies: Vec<Result<&str, &str>>) -> Self {
            Self {
                replies: Mutex::new(
                    replies
                        .into_iter()
                        .map(|result| result.map(str::to_owned).map_err(str::to_owned))
                        .collect(),
                ),
                calls: Mutex::new(Vec::new()),
            }
        }
    }
    impl GitCommands for ScriptedGit {
        fn run(&self, _cwd: &str, command: GitCommand) -> Result<String, String> {
            self.calls.lock().unwrap().push(command.args().unwrap());
            self.replies
                .lock()
                .unwrap()
                .pop_front()
                .expect("unexpected git call")
        }
    }
    fn task(branch: &str) -> WorktreeTaskRequest {
        WorktreeTaskRequest {
            id: 1,
            repository_root: "/fixture/repo".into(),
            branch: branch.into(),
            base_branch: Some("main".into()),
            agent_kind: None,
            focus: true,
            purpose: None,
            issue: None,
        }
    }

    fn purpose_request(purpose: &str) -> PurposeTaskRequest {
        PurposeTaskRequest {
            id: 7,
            checkout_id: "checkout:feature".into(),
            repository_root: "/fixture/repo".into(),
            branch: Some("feature".into()),
            session_workspace_id: Some("w7".into()),
            purpose: purpose.into(),
        }
    }

    #[test]
    fn issue_writer_uses_the_same_token_first_boundary_and_clears_both_values() {
        let server = server(vec![ok(), ok()]);
        let git = ScriptedGit::new(vec![Ok(""), Ok("")]);
        write_workspace_metadata(
            &*server,
            &git,
            &purpose_request("acme/project#42"),
            "issue",
            BranchConfigKey::Issue,
        )
        .unwrap();
        write_workspace_metadata(
            &*server,
            &git,
            &purpose_request(""),
            "issue",
            BranchConfigKey::Issue,
        )
        .unwrap();
        let requests = server.requests();
        assert_eq!(requests[0]["params"]["value"], "acme/project#42");
        assert!(requests[1]["params"]["value"].is_null());
        let calls = git.calls.lock().unwrap();
        assert_eq!(
            calls[0],
            ["config", "--", "branch.feature.issue", "acme/project#42"]
        );
        assert_eq!(
            calls[1],
            ["config", "--unset-all", "--", "branch.feature.issue"]
        );
    }

    #[test]
    fn purpose_writes_the_workspace_token_before_the_branch_description() {
        let server = server(vec![ok()]);
        let git = ScriptedGit::new(vec![Ok("")]);

        assert_eq!(
            write_purpose(&*server, &git, &purpose_request("Ship checkout row D")).unwrap(),
            PurposeTaskOutcome::Saved {
                purpose: "Ship checkout row D".into(),
                token_written: true,
            }
        );

        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["method"], "report_workspace_token");
        assert_eq!(requests[0]["params"]["workspace"], "w7");
        assert_eq!(requests[0]["params"]["token"], "purpose");
        assert_eq!(requests[0]["params"]["value"], "Ship checkout row D");
        assert_eq!(
            git.calls.lock().unwrap().as_slice(),
            [vec![
                "config".to_owned(),
                "--".to_owned(),
                "branch.feature.description".to_owned(),
                "Ship checkout row D".to_owned(),
            ]]
        );
    }

    #[test]
    fn issue_cleanup_distinguishes_branch_switch_detach_removal_and_unregister() {
        let (mut mirror, receiver) = PurposeMirror::recording();
        let mut project = WorkspaceSnapshot {
            agent_presence: Default::default(),
            agent_scope: Default::default(),
            home_issues: Default::default(),
            pull_requests: Vec::new(),
            tasks: Default::default(),
            id: "project".to_owned(),
            label: "Fixture".to_owned(),
            path: "/fixture/repo".to_owned(),
            remote_target_id: None,
            expanded: true,
            device_id: "local".to_owned(),
            repo_name: "repo".to_owned(),
            is_git: true,
            default_branch: Some("main".to_owned()),
            branches: vec!["main".to_owned(), "topic/quoted".to_owned()],
            registered: true,
            temporary: false,
            session_workspace_ids: vec!["w-purpose".to_owned()],
            last_activity_unix_ms: None,
            pinned: false,
            unlisted: false,
            checkouts: vec![crate::model::CheckoutSnapshot {
                id: "checkout".to_owned(),
                workspace_id: "project".to_owned(),
                label: "topic/quoted".to_owned(),
                path: "/fixture/repo/worktrees/topic".to_owned(),
                branch: Some("topic/quoted".to_owned()),
                exists: true,
                is_worktree: true,
                ..Default::default()
            }],
            inactive_checkouts: Default::default(),
            session_folds: Default::default(),
            removal: Default::default(),
            disk: Default::default(),
            cleanup: None,
        };
        mirror.sync(&[], std::slice::from_ref(&project), &HashMap::new());
        project.checkouts[0].branch = Some("other".into());
        mirror.sync(&[], std::slice::from_ref(&project), &HashMap::new());
        project.checkouts[0].branch = None;
        mirror.sync(&[], std::slice::from_ref(&project), &HashMap::new());
        assert!(receiver.try_recv().is_err());
        project.checkouts[0].branch = Some("other".into());
        mirror.sync(&[], std::slice::from_ref(&project), &HashMap::new());
        mirror.sync(&[], &[], &HashMap::new());
        assert!(receiver.try_recv().is_err(), "unregister is not deletion");
        mirror.sync(&[], std::slice::from_ref(&project), &HashMap::new());
        project.checkouts[0].branch = None;
        mirror.sync(&[], std::slice::from_ref(&project), &HashMap::new());
        mirror.sync(&[], std::slice::from_ref(&project), &HashMap::new());
        assert!(receiver.try_recv().is_err(), "detaching is not deletion");
        project.checkouts.clear();
        let space = workspace::SessionSpace {
            checkout: None,
            id: "w-purpose".into(),
            label: "Fixture".into(),
            cwds: vec!["/fixture/repo/worktrees/topic".into()],
            purpose: None,
            owner_mark: None,
        };
        mirror.sync(&[space], &[project], &HashMap::new());
        let PurposeMirrorMessage::RemoveIssue {
            branch,
            workspace_ids,
            ..
        } = receiver
            .try_recv()
            .expect("detached removal still owns cleanup")
        else {
            panic!("expected cleanup")
        };
        assert_eq!(branch, "other");
        assert_eq!(workspace_ids, vec!["w-purpose"]);
        assert!(receiver.try_recv().is_err());
    }
    #[test]
    fn issue_rollback_reports_only_an_uncertain_token_as_unconfirmed() {
        for failed_rollback in [false, true] {
            let rollback = if failed_rollback {
                refused("unavailable", "rollback refused")
            } else {
                ok()
            };
            let server = server(vec![ok(), rollback]);
            let git = ScriptedGit::new(vec![Err("git locked")]);
            let error = write_issue_metadata(
                &*server,
                &git,
                &purpose_request("acme/project#3"),
                Some("acme/project#1"),
            )
            .unwrap_err();
            assert_eq!(error.unconfirmed_token, failed_rollback);
            assert_eq!(server.requests()[1]["params"]["value"], "acme/project#1");
        }
    }

    #[test]
    fn rejected_workspace_token_never_writes_git() {
        let server = server(vec![refused("unavailable", "injected token refusal")]);
        let git = ScriptedGit::new(vec![]);

        let error = write_purpose(&*server, &git, &purpose_request("Keep input")).unwrap_err();

        assert!(error.contains("injected token refusal"));
        assert!(git.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn git_failure_after_a_workspace_token_is_a_partial_save() {
        let server = server(vec![ok()]);
        let git = ScriptedGit::new(vec![Err("injected git lock")]);

        assert_eq!(
            write_purpose(&*server, &git, &purpose_request("Visible live")).unwrap(),
            PurposeTaskOutcome::GitFailed {
                purpose: "Visible live".into(),
                token_written: true,
                detail: "injected git lock".into(),
            }
        );
    }

    #[test]
    fn git_failure_without_a_live_workspace_reports_no_partial_save() {
        let server = server(vec![]);
        let git = ScriptedGit::new(vec![Err("injected git lock")]);
        let mut request = purpose_request("Keep input");
        request.session_workspace_id = None;

        assert_eq!(
            write_purpose(&*server, &git, &request).unwrap(),
            PurposeTaskOutcome::GitFailed {
                purpose: "Keep input".into(),
                token_written: false,
                detail: "injected git lock".into(),
            }
        );
        assert!(server.requests().is_empty());
    }

    #[test]
    fn clearing_a_purpose_clears_the_token_and_branch_description() {
        let server = server(vec![ok()]);
        let git = ScriptedGit::new(vec![Ok("")]);

        assert!(matches!(
            write_purpose(&*server, &git, &purpose_request("")),
            Ok(PurposeTaskOutcome::Saved { purpose, .. }) if purpose.is_empty()
        ));

        let requests = server.requests();
        assert!(requests[0]["params"]["value"].is_null());
        assert_eq!(
            git.calls.lock().unwrap().as_slice(),
            [vec![
                "config".to_owned(),
                "--unset-all".to_owned(),
                "--".to_owned(),
                "branch.feature.description".to_owned(),
            ]]
        );
    }

    #[test]
    fn creation_compensates_a_token_when_the_git_mirror_fails() {
        let server = server(vec![ok(), ok()]);
        let git = ScriptedGit::new(vec![Err("injected git lock")]);

        assert_eq!(
            write_created_purpose(&*server, &git, &purpose_request("Use the fallback")),
            Some(CreatedPurposeFailure {
                detail: "injected git lock".to_owned(),
                unconfirmed_token: None,
            })
        );

        let requests = server.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0]["params"]["value"], "Use the fallback");
        assert!(requests[1]["params"]["value"].is_null());
    }

    #[test]
    fn creation_marks_a_token_unconfirmed_when_git_and_cleanup_both_fail() {
        let server = server(vec![
            ok(),
            refused("unavailable", "injected cleanup refusal"),
        ]);
        let git = ScriptedGit::new(vec![Err("injected git lock")]);

        assert_eq!(
            write_created_purpose(&*server, &git, &purpose_request("Use the fallback")),
            Some(CreatedPurposeFailure {
                detail: "injected git lock; engine token cleanup failed: workspace.report_metadata failed: unavailable: injected cleanup refusal".to_owned(),
                unconfirmed_token: Some("Use the fallback".to_owned()),
            })
        );
        assert_eq!(server.requests().len(), 2);
    }

    #[test]
    fn purpose_mirror_emits_initial_changes_and_clear_for_the_exact_branch() {
        let (mut mirror, receiver) = PurposeMirror::recording();
        let mut space = workspace::SessionSpace {
            checkout: None,
            id: "w-purpose".to_owned(),
            label: "Fixture".to_owned(),
            cwds: vec!["/fixture/repo/worktrees/topic".to_owned()],
            purpose: Some("Initial purpose".to_owned()),
            owner_mark: None,
        };
        let checkout = WorkspaceSnapshot {
            agent_presence: Default::default(),
            agent_scope: Default::default(),
            home_issues: Default::default(),
            pull_requests: Vec::new(),
            tasks: Default::default(),
            id: "project".to_owned(),
            label: "Fixture".to_owned(),
            path: "/fixture/repo".to_owned(),
            remote_target_id: None,
            expanded: true,
            device_id: "local".to_owned(),
            repo_name: "repo".to_owned(),
            is_git: true,
            default_branch: Some("main".to_owned()),
            branches: vec!["main".to_owned(), "topic/quoted".to_owned()],
            registered: true,
            temporary: false,
            session_workspace_ids: vec!["w-purpose".to_owned()],
            last_activity_unix_ms: None,
            pinned: false,
            unlisted: false,
            checkouts: vec![crate::model::CheckoutSnapshot {
                id: "checkout".to_owned(),
                workspace_id: "project".to_owned(),
                label: "topic/quoted".to_owned(),
                path: "/fixture/repo/worktrees/topic".to_owned(),
                branch: Some("topic/quoted".to_owned()),
                exists: true,
                is_worktree: true,
                ..Default::default()
            }],
            inactive_checkouts: Default::default(),
            session_folds: Default::default(),
            removal: Default::default(),
            disk: Default::default(),
            cleanup: None,
        };

        let suppressed = HashMap::from([(
            workspace::comparison_by_names(Path::new("/fixture/repo/worktrees/topic")),
            "Initial purpose".to_owned(),
        )]);
        mirror.sync(
            std::slice::from_ref(&space),
            std::slice::from_ref(&checkout),
            &suppressed,
        );
        assert!(
            receiver.try_recv().is_err(),
            "an unconfirmed creation token is never mirrored back into Git"
        );

        mirror.sync(
            std::slice::from_ref(&space),
            std::slice::from_ref(&checkout),
            &HashMap::new(),
        );
        let PurposeMirrorMessage::Write(initial) = receiver.recv().unwrap() else {
            panic!("initial purpose is a write")
        };
        assert_eq!(initial.workspace_id, "w-purpose");
        assert_eq!(initial.repository_root, "/fixture/repo");
        assert_eq!(initial.branch, "topic/quoted");
        assert_eq!(initial.purpose.as_deref(), Some("Initial purpose"));

        mirror.sync(
            std::slice::from_ref(&space),
            std::slice::from_ref(&checkout),
            &HashMap::new(),
        );
        assert!(
            receiver.try_recv().is_err(),
            "an unchanged token is not rewritten"
        );

        space.purpose = Some("Changed purpose".to_owned());
        mirror.sync(
            std::slice::from_ref(&space),
            std::slice::from_ref(&checkout),
            &HashMap::new(),
        );
        let PurposeMirrorMessage::Write(changed) = receiver.recv().unwrap() else {
            panic!("changed purpose is a write")
        };
        assert_eq!(changed.purpose.as_deref(), Some("Changed purpose"));

        space.purpose = None;
        mirror.sync(
            std::slice::from_ref(&space),
            std::slice::from_ref(&checkout),
            &HashMap::new(),
        );
        let PurposeMirrorMessage::Write(cleared) = receiver.recv().unwrap() else {
            panic!("cleared purpose is a write")
        };
        assert_eq!(cleared.branch, "topic/quoted");
        assert!(cleared.purpose.is_none());
    }

    #[test]
    fn purpose_mirror_uses_the_projects_authoritative_workspace_only() {
        let (mut mirror, receiver) = PurposeMirror::recording();
        let spaces = vec![
            workspace::SessionSpace {
                checkout: None,
                id: "w-outer".to_owned(),
                label: "Outer".to_owned(),
                cwds: vec!["/fixture/repo/worktrees/topic".to_owned()],
                purpose: Some("Outer purpose".to_owned()),
                owner_mark: None,
            },
            workspace::SessionSpace {
                checkout: None,
                id: "w-nested".to_owned(),
                label: "Nested".to_owned(),
                cwds: vec!["/fixture/repo/worktrees/topic/nested".to_owned()],
                purpose: Some("Nested purpose".to_owned()),
                owner_mark: None,
            },
            workspace::SessionSpace {
                checkout: None,
                id: "w-authority".to_owned(),
                label: "Outer second".to_owned(),
                cwds: vec!["/fixture/repo/worktrees/topic".to_owned()],
                purpose: Some("Authoritative purpose".to_owned()),
                owner_mark: None,
            },
        ];
        let project = WorkspaceSnapshot {
            agent_presence: Default::default(),
            agent_scope: Default::default(),
            home_issues: Default::default(),
            pull_requests: Vec::new(),
            tasks: Default::default(),
            id: "outer".to_owned(),
            label: "Outer".to_owned(),
            path: "/fixture/repo".to_owned(),
            remote_target_id: None,
            expanded: true,
            device_id: "local".to_owned(),
            repo_name: "repo".to_owned(),
            is_git: true,
            default_branch: Some("main".to_owned()),
            branches: vec!["topic".to_owned()],
            registered: true,
            temporary: false,
            session_workspace_ids: vec!["w-outer".to_owned(), "w-authority".to_owned()],
            last_activity_unix_ms: None,
            pinned: false,
            unlisted: false,
            checkouts: vec![crate::model::CheckoutSnapshot {
                id: "checkout".to_owned(),
                workspace_id: "outer".to_owned(),
                label: "topic".to_owned(),
                path: "/fixture/repo/worktrees/topic".to_owned(),
                branch: Some("topic".to_owned()),
                exists: true,
                is_worktree: true,
                ..Default::default()
            }],
            inactive_checkouts: Default::default(),
            session_folds: Default::default(),
            removal: Default::default(),
            disk: Default::default(),
            cleanup: None,
        };

        mirror.sync(&spaces, std::slice::from_ref(&project), &HashMap::new());

        let PurposeMirrorMessage::Write(write) = receiver.recv().unwrap() else {
            panic!("the authoritative purpose is a write")
        };
        assert_eq!(write.workspace_id, "w-authority");
        assert_eq!(write.purpose.as_deref(), Some("Authoritative purpose"));
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn purpose_mirror_tracks_source_switches_by_checkout_and_restores_the_last_value() {
        let (mut mirror, receiver) = PurposeMirror::recording();
        let first = workspace::SessionSpace {
            checkout: None,
            id: "w-first".to_owned(),
            label: "First".to_owned(),
            cwds: vec!["/fixture/repo/worktrees/topic".to_owned()],
            purpose: Some("First purpose".to_owned()),
            owner_mark: None,
        };
        let later_without_token = workspace::SessionSpace {
            checkout: None,
            id: "w-later".to_owned(),
            label: "Later".to_owned(),
            cwds: vec!["/fixture/repo/worktrees/topic".to_owned()],
            purpose: None,
            owner_mark: None,
        };
        let mut project = WorkspaceSnapshot {
            agent_presence: Default::default(),
            agent_scope: Default::default(),
            home_issues: Default::default(),
            pull_requests: Vec::new(),
            tasks: Default::default(),
            id: "project".to_owned(),
            label: "Fixture".to_owned(),
            path: "/fixture/repo".to_owned(),
            remote_target_id: None,
            expanded: true,
            device_id: "local".to_owned(),
            repo_name: "repo".to_owned(),
            is_git: true,
            default_branch: Some("main".to_owned()),
            branches: vec!["topic".to_owned()],
            registered: true,
            temporary: false,
            session_workspace_ids: vec!["w-first".to_owned()],
            last_activity_unix_ms: None,
            pinned: false,
            unlisted: false,
            checkouts: vec![crate::model::CheckoutSnapshot {
                id: "checkout".to_owned(),
                workspace_id: "project".to_owned(),
                label: "topic".to_owned(),
                path: "/fixture/repo/worktrees/topic".to_owned(),
                branch: Some("topic".to_owned()),
                exists: true,
                is_worktree: true,
                ..Default::default()
            }],
            inactive_checkouts: Default::default(),
            session_folds: Default::default(),
            removal: Default::default(),
            disk: Default::default(),
            cleanup: None,
        };

        mirror.sync(
            std::slice::from_ref(&first),
            std::slice::from_ref(&project),
            &HashMap::new(),
        );
        let PurposeMirrorMessage::Write(initial) = receiver.recv().unwrap() else {
            panic!("initial purpose is written")
        };
        assert_eq!(initial.workspace_id, "w-first");
        assert_eq!(initial.purpose.as_deref(), Some("First purpose"));

        project.session_workspace_ids.push("w-later".to_owned());
        mirror.sync(
            &[first.clone(), later_without_token],
            std::slice::from_ref(&project),
            &HashMap::new(),
        );
        let PurposeMirrorMessage::Write(cleared) = receiver.recv().unwrap() else {
            panic!("later explicit absence clears the mirror")
        };
        assert_eq!(cleared.workspace_id, "w-later");
        assert!(cleared.purpose.is_none());

        project.session_workspace_ids.pop();
        mirror.sync(
            std::slice::from_ref(&first),
            std::slice::from_ref(&project),
            &HashMap::new(),
        );
        let PurposeMirrorMessage::Write(restored) = receiver.recv().unwrap() else {
            panic!("removing the later workspace restores the earlier value")
        };
        assert_eq!(restored.workspace_id, "w-first");
        assert_eq!(restored.purpose.as_deref(), Some("First purpose"));
    }

    #[test]
    fn refusal_never_authorizes_removal_or_closes_the_next_pane() {
        let server = server(vec![refused("confirmation_required", "close refused")]);
        let result = close_checkout_panes(
            &*server,
            &hide_node::Local::of_process(),
            &["/fixture/topic".into()],
            &["w1:p1".into(), "w1:p2".into()],
            ProcessWait::Skip,
            CONFIRM_TIMEOUT,
        );
        assert!(result.unwrap_err().contains("close refused"));
        assert_eq!(server.requests().len(), 1);
    }
    #[test]
    fn every_requested_pane_must_disappear_before_removal_is_ready() {
        let server = server(vec![
            ok(),
            ok(),
            snapshot(&["w1:p2", "w2:p1"]),
            snapshot(&["w2:p1"]),
        ]);
        close_checkout_panes(
            &*server,
            &hide_node::Local::of_process(),
            &["/fixture/topic".into()],
            &["w1:p1".into(), "w1:p2".into()],
            ProcessWait::Skip,
            CONFIRM_TIMEOUT,
        )
        .unwrap();
        assert!(server.replies.lock().unwrap().is_empty());
        assert_eq!(server.requests()[1]["params"], json!({"pane":"w1:p2"}));
    }
    #[test]
    fn a_new_pane_at_the_checkout_blocks_removal_authorization() {
        let panes = vec![crate::engine::PanePlace {
            pane_id: "w2:p1".into(),
            cwd: Some("/fixture/topic".into()),
            foreground_cwd: Some("/fixture/topic".into()),
        }];
        let (ids, at_checkout) = confirmation_state(&panes, &["/fixture/topic".into()]);
        assert_eq!(ids, vec!["w2:p1"]);
        assert!(at_checkout);
    }
    #[test]
    fn malformed_confirmation_cannot_authorize_removal() {
        let server = server(vec![
            ok(),
            Err(crate::engine::EngineError::Malformed("no panes".into())),
        ]);
        assert!(
            close_checkout_panes(
                &*server,
                &hide_node::Local::of_process(),
                &["/fixture/topic".into()],
                &["w1:p1".into()],
                ProcessWait::Skip,
                CONFIRM_TIMEOUT
            )
            .is_err()
        );
    }
    fn process_info(_pane: &str, shell: u32) -> Reply {
        reply(processes(
            &json!({"shell_pid":shell,"foreground_process_group_id":shell,
            "foreground_processes":[{"pid":shell,"name":"sleep"}]}),
        ))
    }

    /// A child that is ended however the test leaves.
    #[cfg(unix)]
    struct LongLived(std::process::Child);
    #[cfg(unix)]
    impl LongLived {
        fn start() -> Self {
            Self(Command::new("sleep").arg("30").spawn().unwrap())
        }
        fn end(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    #[cfg(unix)]
    impl Drop for LongLived {
        fn drop(&mut self) {
            self.end();
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_wait_goes_on_while_a_process_runs_and_ends_when_it_has() {
        let mut child = LongLived::start();
        let pid = child.0.id();
        let server = server(vec![process_info("w1:p1", pid)]);
        let mut held = pane_processes(&*server, &hide_node::Local::of_process(), "w1:p1").unwrap();
        let mut pauses = 0;
        wait_for_processes_to_end(
            &hide_node::Local::of_process(),
            &mut held,
            Instant::now() + CONFIRM_TIMEOUT,
            |_| {
                pauses += 1;
                child.end();
            },
        )
        .unwrap();
        assert_eq!(
            pauses, 1,
            "it paused once while the child ran and not again"
        );
        assert!(held.is_empty());
    }

    /// A shell with a child of its own that engine does not report, and that
    /// child's pid. On Windows a pane's `cmd.exe` runs the agent through
    /// `powershell.exe`, and the engine reports only the shell and the agent.
    #[cfg(unix)]
    struct ShellWithChild {
        shell: std::process::Child,
        child: u32,
    }
    #[cfg(unix)]
    impl ShellWithChild {
        fn start() -> Self {
            use std::io::BufRead as _;
            let mut shell = Command::new("sh")
                .args(["-c", "sleep 30 & echo $!; wait"])
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let mut line = String::new();
            std::io::BufReader::new(shell.stdout.take().unwrap())
                .read_line(&mut line)
                .unwrap();
            let child = line.trim().parse().unwrap();
            Self { shell, child }
        }
        fn end_shell(&mut self) {
            let _ = self.shell.kill();
            let _ = self.shell.wait();
        }
    }
    #[cfg(unix)]
    impl Drop for ShellWithChild {
        fn drop(&mut self) {
            self.end_shell();
            let _ = hide_platform::process::kill_tree(self.child);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_process_the_shell_started_holds_the_wait_after_the_shell_has_ended() {
        let mut tree = ShellWithChild::start();
        // The engine names the shell alone, as its foreground process too.
        let server = server(vec![process_info("w1:p1", tree.shell.id())]);
        let node = hide_node::Local::of_process();
        let mut held = pane_processes(&*server, &node, "w1:p1").unwrap();
        tree.end_shell();
        let error = wait_for_processes_to_end(&node, &mut held, Instant::now(), |_| {
            panic!("no time is left to wait")
        })
        .unwrap_err();
        // The child is `sh` until it has become `sleep`, which may be after
        // the shell printed its pid; the name is the other test's subject.
        assert!(
            error.message.contains(&format!("pid {})", tree.child)),
            "{}",
            error.message
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_process_still_running_at_the_deadline_fails_the_wait_and_names_it() {
        let child = LongLived::start();
        let pid = child.0.id();
        let server = server(vec![process_info("w1:p1", pid)]);
        let mut held = pane_processes(&*server, &hide_node::Local::of_process(), "w1:p1").unwrap();
        assert_eq!(held.len(), 1);
        // A deadline that has passed still checks once before it fails.
        let error = wait_for_processes_to_end(
            &hide_node::Local::of_process(),
            &mut held,
            Instant::now(),
            |_| panic!("no time is left to wait"),
        )
        .unwrap_err();
        assert!(
            error
                .message
                .contains(&format!("still running (sleep pid {pid})")),
            "{}",
            error.message
        );
        assert_eq!(
            error.running,
            [crate::model::RunningProgram {
                name: "sleep".to_owned(),
                pid
            }]
        );
    }

    #[test]
    fn a_process_that_has_ended_is_not_waited_for() {
        let mut held = vec![PaneProcess {
            pid: u32::MAX - 1,
            started: 1,
            name: "gone".to_owned(),
        }];
        wait_for_processes_to_end(
            &hide_node::Local::of_process(),
            &mut held,
            Instant::now(),
            |_| panic!("nothing to wait for"),
        )
        .unwrap();
        assert!(held.is_empty());
    }

    #[test]
    fn a_pane_reports_each_running_process_once_and_never_the_systems_pids() {
        let me = std::process::id();
        for shell in [0, 1, u32::MAX - 1] {
            let server = server(vec![process_info("w1:p1", shell)]);
            assert!(
                pane_processes(&*server, &hide_node::Local::of_process(), "w1:p1")
                    .unwrap()
                    .is_empty(),
                "pid {shell}"
            );
        }
        // The shell is also the foreground process, and is listed once. It
        // is a child of its own: the test process's pid would also have
        // every other running test's children under it (issue 746).
        let mut command = if cfg!(windows) {
            let mut command = Command::new("ping");
            command.args(["-n", "30", "127.0.0.1"]);
            command
        } else {
            let mut command = Command::new("sleep");
            command.arg("30");
            command
        };
        let mut shell = command.stdout(std::process::Stdio::null()).spawn().unwrap();
        let pid = shell.id();
        let server = server(vec![process_info("w1:p1", pid)]);
        let held = pane_processes(&*server, &hide_node::Local::of_process(), "w1:p1");
        let tree = hide_platform::process::descendants(pid);
        let _ = shell.kill();
        let _ = shell.wait();
        let held = held
            .unwrap()
            .iter()
            .map(|process| process.pid)
            .collect::<Vec<_>>();
        let tree = tree.unwrap();
        assert_eq!(held.iter().filter(|held| **held == pid).count(), 1);
        assert!(
            held.iter().all(|held| *held == pid || tree.contains(held)),
            "only the shell and what runs under it: {held:?}"
        );
        assert!(!held.contains(&me));
    }

    #[test]
    fn a_pane_whose_processes_cannot_be_read_closes_no_pane() {
        let server = server(vec![refused("pane_not_found", "no such pane")]);
        let error = close_checkout_panes(
            &*server,
            &hide_node::Local::of_process(),
            &["/fixture/topic".into()],
            &["w1:p1".into(), "w1:p2".into()],
            ProcessWait::ForEnd,
            CONFIRM_TIMEOUT,
        )
        .unwrap_err();
        assert!(error.contains("pane.process_info failed"), "{error}");
        assert_eq!(server.requests().len(), 1);
    }

    #[test]
    fn a_wait_that_is_skipped_never_asks_for_processes() {
        let server = server(vec![ok(), snapshot(&[])]);
        close_checkout_panes(
            &*server,
            &hide_node::Local::of_process(),
            &["/fixture/topic".into()],
            &["w1:p1".into()],
            ProcessWait::Skip,
            CONFIRM_TIMEOUT,
        )
        .unwrap();
        assert_eq!(server.requests()[0]["method"], "close_pane");
    }

    #[test]
    fn confirmation_timeout_cannot_authorize_removal() {
        let server = server(vec![ok(), snapshot(&["w1:p1"])]);
        assert!(
            close_checkout_panes(
                &*server,
                &hide_node::Local::of_process(),
                &["/fixture/topic".into()],
                &["w1:p1".into()],
                ProcessWait::Skip,
                Duration::from_millis(20)
            )
            .unwrap_err()
            .contains("Timed out")
        );
    }
    #[test]
    fn open_uses_repository_context_and_existing_pane_focus_is_exact() {
        let server = server(vec![
            reply(crate::engine::OpenedWorktree {
                tab_label: "1".into(),
                workspace_id: "w2".into(),
                label: "topic".into(),
                tab_id: "w2:t1".into(),
                pane_id: "w2:p1".into(),
                already_open: false,
            }),
            ok(),
        ]);
        open_worktree(&*server, "/fixture/topic", "/fixture/main", None).unwrap();
        open_worktree(&*server, "/fixture/topic", "/fixture/main", Some("w1:p2")).unwrap();
        let requests = server.requests();
        assert_eq!(requests[0]["method"], "open_worktree");
        assert_eq!(
            requests[0]["params"],
            json!({"repository_root":"/fixture/main","path":"/fixture/topic","focus":true})
        );
        assert_eq!(requests[1]["method"], "focus_pane");
        assert_eq!(requests[1]["params"], json!({"pane":"w1:p2"}));
    }
    #[test]
    fn open_preserves_the_server_rejection() {
        let server = server(vec![refused("not_found", "checkout no longer exists")]);
        assert!(
            open_worktree(&*server, "/fixture/topic", "/fixture/main", None)
                .unwrap_err()
                .contains("checkout no longer exists")
        );
    }

    #[test]
    fn created_path_mismatch_is_rolled_back() {
        let missing = "/private/tmp/hide-created-path-missing";
        let server = server(vec![
            worktree_created(missing, "feature"),
            worktree_list(missing, "other"),
            ok(),
            worktree_list(missing, "other"),
        ]);
        let error = create_worktree(
            &*server,
            &hide_node::Local::of_process(),
            true,
            &task("feature"),
        )
        .unwrap_err();
        assert!(error.contains("rolled back"));
        assert!(!Path::new(missing).exists());
        let methods = server
            .requests()
            .iter()
            .map(|request| request["method"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(
            methods,
            [
                "create_worktree",
                "worktree_path",
                "remove_worktree",
                "worktree_path"
            ]
        );
    }

    /// B27: a host that cannot answer whether the created folder exists
    /// leaves the worktree as created; nothing is rolled back for it.
    #[test]
    fn an_unanswered_folder_check_keeps_the_created_worktree() {
        struct Busy;
        impl crate::node_access::NodeLink for Busy {
            fn call(
                &self,
                _call: hide_node_link::protocol::Call,
                _timeout: std::time::Duration,
            ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
                Err(crate::node_access::LinkError::Unknown(
                    "The device did not answer in time".to_owned(),
                ))
            }
        }
        let path = "/private/tmp/hide-created-unanswered";
        let server = server(vec![
            worktree_created(path, "feature"),
            worktree_list(path, "feature"),
        ]);
        let error = create_worktree(&*server, &Busy, false, &task("feature")).unwrap_err();
        assert!(error.contains("it was kept"), "{error}");
        // No retry of the creation can succeed, so the next step is named.
        assert!(error.contains("start the agent in its pane"), "{error}");
        let methods = server
            .requests()
            .iter()
            .map(|request| request["method"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        assert!(
            !methods.iter().any(|method| method == "remove_worktree"),
            "{methods:?}"
        );
    }

    #[test]
    fn created_path_alias_is_not_a_mismatch() {
        let folder = tempfile::Builder::new()
            .prefix("hide-created-path-alias-")
            .tempdir_in("/tmp")
            .unwrap();
        let root = folder.path().to_path_buf();
        let response_path = root.to_string_lossy().into_owned();
        let listed_path = hide_platform::fs::identity::canonical(&root)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let server = server(vec![
            worktree_created(&response_path, "feature"),
            worktree_list(&listed_path, "feature"),
        ]);

        let outcome = create_worktree(
            &*server,
            &hide_node::Local::of_process(),
            true,
            &task("feature"),
        )
        .unwrap();
        assert_eq!(outcome.path, response_path);
        assert_eq!(
            server
                .requests()
                .iter()
                .map(|request| request["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["create_worktree", "worktree_path"]
        );
    }

    /// A new worktree an agent starts in has its first tab replaced by one
    /// running the account's shell with Hide's integration, so the start is
    /// typed only after that shell marked its first prompt, never into a
    /// question its startup files ask (with-hide/hide-private#57). A worktree
    /// with no agent keeps the tab the engine made.
    #[test]
    fn a_new_worktree_an_agent_starts_in_runs_the_integrated_shell() {
        struct Integrated;
        impl crate::node_access::NodeLink for Integrated {
            fn call(
                &self,
                call: hide_node_link::protocol::Call,
                _timeout: std::time::Duration,
            ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
                use hide_node_link::protocol::Call;
                Ok(crate::node_access::LinkAnswer::Parsed(match call {
                    Call::Directory { path } => json!(path),
                    Call::ShellIntegration => json!({"command": ["/bin/zsh", "-l"],
                        "readiness": "integrated", "env": {"ZDOTDIR": "/hide/zsh"}}),
                    other => panic!("unexpected call {other:?}"),
                }))
            }
        }
        let path = "/fixture/repo.worktrees/feature";
        let replaced = reply(("w2:t2".to_owned(), "w2:p2".to_owned()));
        let replacing = server(vec![
            worktree_created(path, "feature"),
            worktree_list(path, "feature"),
            replaced,
        ]);
        let outcome = create_worktree(
            &*replacing,
            &Integrated,
            true,
            &WorktreeTaskRequest {
                agent_kind: Some("codex".into()),
                ..task("feature")
            },
        )
        .unwrap();
        assert_eq!(
            (outcome.pane_id.as_str(), outcome.created_tab_id.as_deref()),
            ("w2:p2", Some("w2:t2"))
        );
        assert_eq!(
            outcome.shell,
            crate::agent_start::ShellStart::Integrated {
                program: "zsh".into()
            }
        );
        let requests = replacing.requests();
        let apply = &requests[2];
        assert_eq!(apply["method"], "launch_tab");
        assert_eq!(apply["params"]["replace"], "w2:t1");
        assert_eq!(apply["params"]["focus"], true);
        drop(requests);

        let plain = server(vec![
            worktree_created(path, "feature"),
            worktree_list(path, "feature"),
        ]);
        let outcome = create_worktree(&*plain, &Integrated, true, &task("feature")).unwrap();
        assert_eq!(outcome.pane_id, "w2:p1");
        assert_eq!(outcome.shell, crate::agent_start::ShellStart::Plain);
    }

    #[test]
    fn migrate_branch_blocked_when_dirty() {
        let git = ScriptedGit::new(vec![Ok(" M file")]);
        let server = server(vec![]);
        let error = migrate_branch(
            &*server,
            &hide_node::Local::of_process(),
            &git,
            &task("feature"),
        )
        .unwrap_err();
        assert!(error.contains("uncommitted changes"));
        assert!(server.requests().is_empty());
    }

    #[test]
    fn migrate_branch_moves_branch_to_worktree() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_path_buf();
        let path = root.to_string_lossy().into_owned();
        let server = server(vec![
            worktree_created(&path, "feature"),
            worktree_list(&path, "feature"),
        ]);
        let git = ScriptedGit::new(vec![Ok(""), Ok("feature"), Ok("")]);
        let outcome = migrate_branch(
            &*server,
            &hide_node::Local::of_process(),
            &git,
            &task("feature"),
        )
        .unwrap();
        assert_eq!(outcome.path, path);
        assert_eq!(
            git.calls.lock().unwrap()[2],
            ["checkout", "--no-overwrite-ignore", "main", "--"]
        );
        let requests = server.requests();
        let create = requests
            .iter()
            .find(|request| request["method"] == "create_worktree")
            .unwrap();
        assert_eq!(
            create["params"]["focus"], false,
            "migration must not move engine focus"
        );
    }

    #[test]
    fn a_checkout_tab_is_focused_in_the_engine_only_when_the_request_asks() {
        for focus in [true, false] {
            let server = server(vec![reply(("w9:t2".to_owned(), "w9:p2".to_owned()))]);
            let outcome = create_checkout_tab(
                &*server,
                &CheckoutTabRequest {
                    start: None,
                    id: 1,
                    agent_kind: None,
                    checkout_path: "/repo".into(),
                    label: "Tab 2".into(),
                    host: crate::checkout_owner::TabHost::Workspace("w9".into()),
                    focus,
                    resume_scope: None,
                    resume_reference: None,
                    cwd: "/repo".into(),
                },
                None,
            )
            .unwrap();
            assert_eq!(outcome.pane_id, "w9:p2");
            let requests = server.requests();
            assert_eq!(requests[0]["method"], "create_tab");
            assert_eq!(requests[0]["params"]["focus"], focus);
        }
    }

    #[test]
    fn migrate_branch_restores_on_failure() {
        let server = server(vec![refused("injected", "pane creation failed")]);
        let git = ScriptedGit::new(vec![Ok(""), Ok("feature"), Ok(""), Ok("")]);
        let error = migrate_branch(
            &*server,
            &hide_node::Local::of_process(),
            &git,
            &task("feature"),
        )
        .unwrap_err();
        assert!(error.contains("restored the main worktree to feature"));
        assert_eq!(
            git.calls.lock().unwrap()[3],
            ["checkout", "--no-overwrite-ignore", "feature", "--"]
        );
        assert_eq!(
            server
                .requests()
                .iter()
                .map(|request| request["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["create_worktree"]
        );
    }

    #[test]
    fn migrate_branch_leaves_panes_and_focus() {
        let git = ScriptedGit::new(vec![Ok(""), Ok("feature"), Ok(""), Ok("")]);
        let server = server(vec![refused("injected", "create failed")]);
        let _ = migrate_branch(
            &*server,
            &hide_node::Local::of_process(),
            &git,
            &task("feature"),
        );
        assert!(
            server
                .requests()
                .iter()
                .all(|request| request["method"] != "focus_pane"
                    && request["method"] != "close_pane")
        );
    }

    #[test]
    fn migrate_branch_does_not_remove_an_unowned_worktree_after_create_failure() {
        let server = server(vec![refused(
            "injected",
            "create failed after another client used the branch",
        )]);
        let git = ScriptedGit::new(vec![Ok(""), Ok("feature"), Ok(""), Ok("")]);

        let error = migrate_branch(
            &*server,
            &hide_node::Local::of_process(),
            &git,
            &task("feature"),
        )
        .unwrap_err();

        assert!(error.contains("restored the main worktree to feature"));
        assert_eq!(
            server
                .requests()
                .iter()
                .map(|request| request["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["create_worktree"],
            "an ambiguous create failure must not remove a worktree it cannot prove it owns"
        );
    }

    #[test]
    fn migrate_branch_checkout_failure_leaves_repo_untouched() {
        let git = ScriptedGit::new(vec![
            Ok(""),
            Ok("feature"),
            Err("injected checkout failure"),
        ]);
        let server = server(vec![]);
        let error = migrate_branch(
            &*server,
            &hide_node::Local::of_process(),
            &git,
            &task("feature"),
        )
        .unwrap_err();
        assert!(error.contains("checkout base branch"));
        assert_eq!(git.calls.lock().unwrap().len(), 3);
        assert!(server.requests().is_empty());
    }

    #[test]
    fn migrate_branch_refuses_before_overwriting_an_ignored_file() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_path_buf();
        let run = |args: &[&str]| {
            let output = Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(args)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "git command failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        };
        run(&["init", "-b", "main"]);
        run(&["config", "user.name", "Fixture"]);
        run(&["config", "user.email", "fixture@example.invalid"]);
        run(&["config", "commit.gpgsign", "false"]);
        std::fs::write(root.join("ignored.txt"), "base bytes").unwrap();
        run(&["add", "ignored.txt"]);
        run(&["commit", "-m", "base"]);
        run(&["checkout", "-b", "feature"]);
        run(&["rm", "ignored.txt"]);
        std::fs::write(root.join(".gitignore"), "ignored.txt\n").unwrap();
        run(&["add", ".gitignore"]);
        run(&["commit", "-m", "ignore path"]);
        std::fs::write(root.join("ignored.txt"), "private ignored bytes").unwrap();

        let server = server(vec![]);
        let request = WorktreeTaskRequest {
            repository_root: root.to_string_lossy().into_owned(),
            branch: "feature".into(),
            base_branch: Some("main".into()),
            ..task("feature")
        };
        let node = hide_node::Local::of_process();
        let error = migrate_branch(&*server, &node, &NodeGit(&node), &request).unwrap_err();

        assert!(error.contains("checkout base branch"));
        assert_eq!(
            std::fs::read_to_string(root.join("ignored.txt")).unwrap(),
            "private ignored bytes"
        );
        let branch = NodeGit(&node)
            .run(root.to_str().unwrap(), GitCommand::CurrentBranch)
            .unwrap();
        assert_eq!(branch, "feature");
        assert!(server.requests().is_empty());
    }

    #[test]
    fn migrate_branch_restore_failure_reports_repo_state() {
        let server = server(vec![refused("injected", "create failed")]);
        let git = ScriptedGit::new(vec![
            Ok(""),
            Ok("feature"),
            Ok(""),
            Err("injected restore failure"),
            Ok("main"),
        ]);
        let error = migrate_branch(
            &*server,
            &hide_node::Local::of_process(),
            &git,
            &task("feature"),
        )
        .unwrap_err();
        assert!(error.contains("main worktree is now on main"));
        assert!(error.contains("open the repository at /fixture/repo and check out feature"));
    }

    fn agent(status: &str) -> Value {
        json!({
            "pane_id": "w1:p1", "tab_id": "w1:t1", "workspace_id": "w1", "terminal_id": "term_1",
            "agent": "claude", "agent_status": status, "state_change_seq": 1,
            "focused": false, "interactive_ready": true, "revision": 0
        })
    }
    fn shell_ready() -> Reply {
        reply(processes(
            &json!({"shell_pid":4100,"foreground_process_group_id":4100,
            "foreground_processes":[{"pid":4100,"name":"zsh"}]}),
        ))
    }
    fn started() -> Reply {
        reply(crate::engine::StartedAgent {
            pane_id: "w1:p1".into(),
            terminal_id: Some("term_1".into()),
        })
    }
    fn requests_of(server: &Server) -> Vec<Value> {
        server.requests()
    }

    fn methods_of(requests: &[Value]) -> Vec<&str> {
        requests
            .iter()
            .map(|request| request["method"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn a_native_archive_resume_never_launches_an_unconfirmed_or_superseded_owner() {
        for (kind, flag) in [("pi", "--session"), ("omp", "--resume")] {
            native_archive_resume_journey(kind, flag);
        }
    }

    fn native_archive_resume_journey(kind: &str, flag: &str) {
        let home = tempfile::tempdir().unwrap();
        let cwd = hide_platform::fs::identity::canonical(home.path()).unwrap();
        let folder = crate::fixture::native_session_folder(home.path(), kind, &cwd);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("native.jsonl");
        let header = format!(
            "{}\n",
            json!({"type":"session", "version":3, "id":"native-pi", "cwd":cwd})
        );
        std::fs::write(&path, &header).unwrap();
        std::fs::copy(&path, folder.join("duplicate.jsonl")).unwrap();
        let node = hide_node::Local::new(Some(home.path().to_path_buf()));
        let make = || PendingAgentStart {
            resume_reference: Some(crate::sidebar::SessionAgentSessionPayload {
                kind: "path".into(),
                value: path.display().to_string(),
            }),
            pane_id: "w1:p1".into(),
            kind: kind.into(),
            prompt: None,
            args: vec![flag.into(), "native-pi".into()],
            resume_scope: Some(hide_session::SessionReadScope {
                id: "native-pi".into(),
                cwd: cwd.display().to_string(),
            }),
            codex_daemon: Default::default(),
            shell: crate::agent_start::ShellStart::Plain,
            made_worktree: None,
            profile: None,
        };
        let server = server(vec![]);
        assert_eq!(
            launch_with_prompt(&*server, Some(&node), 7, make()),
            TaskAgentOutcome::Failed(AgentFailure::reason("session_route_unconfirmed"))
        );
        let mut missing_scope = make();
        missing_scope.resume_scope = None;
        assert_eq!(
            launch_with_prompt(&*server, Some(&node), 7, missing_scope),
            TaskAgentOutcome::Failed(AgentFailure::reason("session_resume_scope_required"))
        );
        std::fs::remove_file(folder.join("duplicate.jsonl")).unwrap();
        let other_history = format!(
            "{header}{}\n",
            json!({"type":"message", "id":"other-message", "message":{"role":"assistant", "content":[{"type":"text", "text":"different history"}]}})
        );
        std::fs::write(folder.join("other.jsonl"), &other_history).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            launch_with_prompt(&*server, Some(&node), 7, make()),
            TaskAgentOutcome::Failed(AgentFailure::reason("session_route_unconfirmed"))
        );
        assert_eq!(
            std::fs::read_to_string(folder.join("other.jsonl")).unwrap(),
            other_history
        );
        std::fs::remove_file(folder.join("other.jsonl")).unwrap();
        std::fs::write(&path, header.replace("native-pi", "native-pi-prefix")).unwrap();
        assert_eq!(
            launch_with_prompt(&*server, Some(&node), 7, make()),
            TaskAgentOutcome::Failed(AgentFailure::reason("session_route_unconfirmed"))
        );
        std::fs::write(&path, &header).unwrap();
        assert_eq!(
            launch_with_prompt_checked(
                &*server,
                Some(&node),
                Some(&node),
                7,
                make(),
                None,
                &|| Err("session_resume_intent_changed".into())
            ),
            TaskAgentOutcome::Failed(AgentFailure::reason("session_resume_intent_changed"))
        );
        assert!(requests_of(&server).is_empty());
        assert_eq!(std::fs::read_to_string(path).unwrap(), header);
    }

    /// The installed CLI help fixes these expectations independently of the
    /// adapter. A first prompt rides the start, after `--` so one that starts
    /// with `-` is never read as an option, only for an agent that declares
    /// the launch prompt; Pi's and agy's is typed once the agent takes input,
    /// with the same start otherwise.
    #[test]
    fn a_first_prompt_rides_the_start_only_where_the_agent_declares_it() {
        let model = Some("fixture-model");
        // Pi asks no permission question, so full access adds nothing to it.
        for (kind, prompt, full_access) in [
            (
                "claude",
                &["--", "-fix the tests"][..],
                &crate::agent_permission::CLAUDE_FULL_ACCESS[..],
            ),
            (
                "codex",
                &["--", "-fix the tests"][..],
                &crate::agent_permission::CODEX_FULL_ACCESS[..],
            ),
            ("grok", &["--", "-fix the tests"][..], &["--always-approve"]),
            ("pi", &[][..], &[]),
            // agy runs `-i` behind its folder trust question, so its first
            // prompt is typed after that question like any other.
            ("agy", &[][..], &["--dangerously-skip-permissions"]),
            ("omp", &["--", "-fix the tests"][..], &["--auto-approve"]),
        ] {
            // No Windows journey cell proves a launch, so there every first
            // prompt is typed.
            let typed = prompt.is_empty() || cfg!(windows);
            let mut replies = vec![shell_ready(), started()];
            if typed {
                replies.extend(typed_replies(kind));
            }
            let server = server(replies);
            let args = crate::runtime::agent_choice::agent_arguments(
                Some(kind),
                model,
                &crate::agent_permission::AgentPermission::Full,
            );
            let outcome = launch_with_prompt(
                &*server,
                Some(&Starts(StartForm::Program)),
                7,
                PendingAgentStart {
                    resume_reference: None,
                    resume_scope: None,
                    pane_id: "w1:p1".into(),
                    kind: kind.into(),
                    prompt: Some("-fix the tests".into()),
                    args,
                    codex_daemon: crate::codex_launch::CodexDaemon::Unsupported,
                    shell: crate::agent_start::ShellStart::Plain,
                    made_worktree: None,
                    profile: None,
                },
            );
            assert!(
                matches!(outcome, TaskAgentOutcome::Started(_)),
                "{kind}: {outcome:?}"
            );
            let requests = requests_of(&server);
            let mut methods = vec!["pane_processes", "start_agent"];
            if typed {
                methods.extend(["delivery_agent", "prompt_agent"]);
                assert_eq!(requests[3]["params"]["text"], "-fix the tests", "{kind}");
            }
            assert_eq!(methods_of(&requests), methods, "{kind}");
            let mut expected: Vec<&str> = full_access.to_vec();
            expected.extend(model.into_iter().flat_map(|m| ["--model", m]));
            if !typed {
                expected.extend(prompt.iter().copied());
            }
            assert_eq!(requests[1]["params"]["args"], json!(expected), "{kind}");
            assert_eq!(requests[1]["params"]["kind"], kind);
        }
    }

    /// PRD overview-request-view D-20: a Codex that has the shared daemon is
    /// started without it, ahead of its first prompt.
    #[test]
    fn a_device_worktree_start_records_trust_on_the_pane_node_or_refuses_without_one() {
        let home = tempfile::tempdir().unwrap();
        let tree = home.path().join("tree");
        std::fs::create_dir_all(tree.join(".git")).unwrap();
        let wire = hide_platform::path::to_wire(&tree).unwrap();
        let resolved = hide_platform::fs::identity::canonical(&tree).unwrap();
        let node = hide_node::Local::new(Some(home.path().to_path_buf()));
        let make = || PendingAgentStart {
            resume_reference: None,
            resume_scope: None,
            pane_id: "w1:p1".into(),
            kind: "claude".into(),
            prompt: None,
            args: Vec::new(),
            codex_daemon: crate::codex_launch::CodexDaemon::Unsupported,
            shell: crate::agent_start::ShellStart::Plain,
            made_worktree: Some(wire.clone()),
            profile: None,
        };
        // A device start: no agent node (its engine answers for its PATH), a
        // pane node that is the device's.
        let server = server(vec![shell_ready(), started()]);
        let outcome =
            launch_with_prompt_checked(&*server, None, Some(&node), 7, make(), None, &|| Ok(()));
        assert!(
            matches!(outcome, TaskAgentOutcome::Started(_)),
            "{outcome:?}"
        );
        let written: Value =
            serde_json::from_slice(&std::fs::read(home.path().join(".claude.json")).unwrap())
                .unwrap();
        let key = resolved.to_str().unwrap().replace('\\', "/");
        assert_eq!(
            written["projects"][key.as_str()]["hasTrustDialogAccepted"],
            true
        );
        // With no pane node the start refuses before the engine is asked.
        let server = self::server(vec![]);
        let TaskAgentOutcome::Failed(reason) =
            launch_with_prompt_checked(&*server, None, None, 7, make(), None, &|| Ok(()))
        else {
            panic!("a start without the pane's machine went ahead")
        };
        assert_eq!(reason.reason, "agent_trust_unavailable", "{reason:?}");
        assert!(requests_of(&server).is_empty());
    }

    #[test]
    fn an_unknown_codex_first_start_refuses_before_contacting_the_engine() {
        let server = server(vec![]);
        let outcome = launch_with_prompt(
            &*server,
            Some(&Starts(StartForm::Program)),
            7,
            PendingAgentStart {
                resume_reference: None,
                resume_scope: None,
                pane_id: "w1:p1".into(),
                kind: "codex".into(),
                prompt: Some("fix the tests".into()),
                args: Vec::new(),
                codex_daemon: crate::codex_launch::CodexDaemon::Unknown,
                shell: crate::agent_start::ShellStart::Plain,
                made_worktree: None,
                profile: None,
            },
        );
        let TaskAgentOutcome::Failed(reason) = outcome else {
            panic!("start succeeded")
        };
        assert_eq!(reason.reason, crate::codex_launch::CAPABILITY_UNKNOWN);
        assert!(requests_of(&server).is_empty());
    }

    /// The chosen agent is looked up on the node that would run it, and one
    /// it lacks fails the start before the engine types anything into the pane.
    #[test]
    fn an_agent_missing_from_its_node_fails_before_contacting_the_engine() {
        struct Missing(Mutex<Vec<hide_node_link::protocol::Call>>);
        impl crate::node_access::NodeLink for Missing {
            fn call(
                &self,
                call: hide_node_link::protocol::Call,
                _timeout: std::time::Duration,
            ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
                self.0.lock().unwrap().push(call);
                Ok(crate::node_access::LinkAnswer::Parsed(
                    serde_json::Value::Null,
                ))
            }
        }
        let node = Missing(Mutex::default());
        let server = server(vec![]);
        let outcome = launch_with_prompt(
            &*server,
            Some(&node),
            7,
            PendingAgentStart {
                resume_reference: None,
                resume_scope: None,
                pane_id: "w1:p1".into(),
                kind: "claude".into(),
                prompt: None,
                args: Vec::new(),
                codex_daemon: Default::default(),
                shell: crate::agent_start::ShellStart::Plain,
                made_worktree: None,
                profile: None,
            },
        );
        assert_eq!(
            outcome,
            TaskAgentOutcome::Failed(AgentFailure::with_detail(
                "agent_start.not_installed",
                "claude is not installed on the daemon's PATH"
            ))
        );
        assert_eq!(
            *node.0.lock().unwrap(),
            [hide_node_link::protocol::Call::AgentInstalled {
                name: "claude".into()
            }]
        );
        assert!(requests_of(&server).is_empty());
    }

    /// Issue 666: the node looks a name up on its `PATH`, so the pane's start
    /// asks about the program the engine's definition starts the agent by and
    /// names that program when it is missing, not the agent's kind. A kind
    /// that can start has the name of its executable until an operator's
    /// definition names another (`claude` run as `claude-beta`).
    #[test]
    fn an_agent_is_looked_up_on_its_node_by_its_definitions_first_executable_not_its_kind() {
        struct Missing(Mutex<Vec<hide_node_link::protocol::Call>>);
        impl crate::node_access::NodeLink for Missing {
            fn call(
                &self,
                call: hide_node_link::protocol::Call,
                _timeout: std::time::Duration,
            ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
                self.0.lock().unwrap().push(call);
                Ok(crate::node_access::LinkAnswer::Parsed(
                    serde_json::Value::Null,
                ))
            }
        }
        let mut definitions = hide_agent_adapter::definition::builtins().to_vec();
        definitions
            .iter_mut()
            .find(|definition| definition.id == "claude-code")
            .expect("the built-in Claude Code definition")
            .executables = vec!["claude-beta".to_owned()];
        let node = Missing(Mutex::default());
        let server = server(vec![]);
        (*server).set_agent_definitions(Arc::new(hide_agent_adapter::definition::Catalog {
            definitions,
            rejected: Vec::new(),
            logos: Default::default(),
            set_aside: Vec::new(),
            set_aside_total: 0,
        }));
        let outcome = launch_with_prompt(
            &*server,
            Some(&node),
            7,
            PendingAgentStart {
                resume_reference: None,
                resume_scope: None,
                pane_id: "w1:p1".into(),
                kind: "claude".into(),
                prompt: None,
                args: Vec::new(),
                codex_daemon: Default::default(),
                shell: crate::agent_start::ShellStart::Plain,
                made_worktree: None,
                profile: None,
            },
        );
        assert_eq!(
            outcome,
            TaskAgentOutcome::Failed(AgentFailure::with_detail(
                "agent_start.not_installed",
                "claude-beta is not installed on the daemon's PATH"
            ))
        );
        assert_eq!(
            *node.0.lock().unwrap(),
            [hide_node_link::protocol::Call::AgentInstalled {
                name: "claude-beta".into()
            }]
        );
    }

    #[test]
    fn a_codex_with_the_shared_daemon_starts_without_it() {
        let server = server(vec![shell_ready(), started()]);
        let outcome = launch_with_prompt(
            &*server,
            Some(&Starts(StartForm::Program)),
            7,
            PendingAgentStart {
                resume_reference: None,
                resume_scope: None,
                pane_id: "w1:p1".into(),
                kind: "codex".into(),
                prompt: Some("fix the tests".into()),
                args: Vec::new(),
                codex_daemon: crate::codex_launch::CodexDaemon::Present,
                shell: crate::agent_start::ShellStart::Plain,
                made_worktree: None,
                profile: None,
            },
        );
        assert!(
            matches!(outcome, TaskAgentOutcome::Started(_)),
            "{outcome:?}"
        );
        let requests = requests_of(&server);
        assert_eq!(
            requests[1]["params"]["args"],
            json!(["--no-daemon", "--", "fix the tests"])
        );
    }

    /// D-26, B31: a multi-line prompt still travels as the CLI's own
    /// argument, its line breaks as LF and its tabs as spaces; nothing is
    /// typed into the pane, where a startup question would take it.
    #[test]
    fn a_multi_line_prompt_travels_as_one_argument_and_is_never_typed() {
        let server = server(vec![shell_ready(), started()]);
        let outcome = launch_with_prompt(
            &*server,
            Some(&Starts(StartForm::Program)),
            7,
            PendingAgentStart {
                resume_reference: None,
                resume_scope: None,
                pane_id: "w1:p1".into(),
                kind: "claude".into(),
                prompt: Some("1\nfix the tests\r\n\tthen push".into()),
                args: vec!["--model".into(), "opus".into()],
                codex_daemon: Default::default(),
                shell: crate::agent_start::ShellStart::Plain,
                made_worktree: None,
                profile: None,
            },
        );
        assert!(
            matches!(outcome, TaskAgentOutcome::Started(_)),
            "{outcome:?}"
        );
        let requests = requests_of(&server);
        assert_eq!(methods_of(&requests), ["pane_processes", "start_agent"]);
        assert_eq!(
            requests[1]["params"]["args"],
            json!(["--model", "opus", "--", "1\nfix the tests\n    then push"])
        );
    }

    /// B31: a prompt with a character that cannot be passed fails the start
    /// with the reason, and the engine is not asked at all.
    #[test]
    fn a_prompt_with_another_control_character_fails_the_start_before_the_engine() {
        let server = server(vec![]);
        let outcome = launch_with_prompt(
            &*server,
            Some(&Starts(StartForm::Program)),
            7,
            PendingAgentStart {
                resume_reference: None,
                resume_scope: None,
                pane_id: "w1:p1".into(),
                kind: "claude".into(),
                prompt: Some("fix\u{7}the bell".into()),
                args: Vec::new(),
                codex_daemon: Default::default(),
                shell: crate::agent_start::ShellStart::Plain,
                made_worktree: None,
                profile: None,
            },
        );
        let TaskAgentOutcome::Failed(message) = outcome else {
            panic!("expected a failed start, got {outcome:?}");
        };
        assert_eq!(message.reason, "agent_start.invalid_prompt");
        assert!(
            message.detail.as_deref().unwrap().contains("U+0007"),
            "{message:?}"
        );
        assert!(requests_of(&server).is_empty());
    }

    /// A prompt over the cap fails the start before the engine is asked, rather
    /// than failing inside the pane's shell where no one reads it.
    #[test]
    fn a_prompt_over_the_cap_fails_the_start_before_the_engine() {
        let server = server(vec![]);
        let at_cap = "가".repeat(crate::start_prompt::MAX_PROMPT_BYTES / 3);
        assert!(crate::start_prompt::prompt_argument(&at_cap).is_ok());
        let outcome = launch_with_prompt(
            &*server,
            Some(&Starts(StartForm::Program)),
            7,
            PendingAgentStart {
                resume_reference: None,
                resume_scope: None,
                pane_id: "w1:p1".into(),
                kind: "claude".into(),
                prompt: Some(format!("{at_cap}a\n")),
                args: Vec::new(),
                codex_daemon: Default::default(),
                shell: crate::agent_start::ShellStart::Plain,
                made_worktree: None,
                profile: None,
            },
        );
        let TaskAgentOutcome::Failed(message) = outcome else {
            panic!("expected a failed start, got {outcome:?}");
        };
        assert_eq!(message.reason, "agent_start.invalid_prompt");
        assert!(
            message.detail.as_deref().unwrap().contains("64 KB"),
            "{message:?}"
        );
        assert!(requests_of(&server).is_empty());
    }

    /// B31: a start the engine refuses is a failed start with the engine's reason; the
    /// agent is not started again without its prompt.
    #[test]
    fn a_refused_start_is_reported_and_not_retried_without_the_prompt() {
        let server = server(vec![
            shell_ready(),
            refused(
                "invalid_agent_argument",
                "agent arguments cannot be encoded safely for the target shell",
            ),
        ]);
        let outcome = launch_with_prompt(
            &*server,
            Some(&Starts(StartForm::Program)),
            7,
            PendingAgentStart {
                resume_reference: None,
                resume_scope: None,
                pane_id: "w1:p1".into(),
                kind: "claude".into(),
                prompt: Some("fix the tests".into()),
                args: Vec::new(),
                codex_daemon: Default::default(),
                shell: crate::agent_start::ShellStart::Plain,
                made_worktree: None,
                profile: None,
            },
        );
        let TaskAgentOutcome::Failed(message) = outcome else {
            panic!("expected a failed start, got {outcome:?}");
        };
        assert_eq!(message.reason, "agent_start.refused_by_engine");
        assert!(
            message
                .detail
                .as_deref()
                .unwrap()
                .contains("invalid_agent_argument"),
            "{message:?}"
        );
        assert_eq!(
            methods_of(&requests_of(&server)),
            ["pane_processes", "start_agent"]
        );
    }

    /// A task's agent whose profile's program did not start fails the task
    /// by the profile's own reason, with the executor's sentence; one whose
    /// start is not known may run, so the task says so rather than failing.
    #[test]
    fn a_profiles_program_that_did_not_start_fails_the_task_by_the_profiles_reason() {
        let sentence = "Claude Code · gw could not start /opt/gw: Bad CPU type in executable";
        for (code, unknown) in [
            (crate::launch::PROFILE_REFUSED, false),
            (crate::launch::PROFILE_UNCONFIRMED, true),
        ] {
            let server = server(vec![shell_ready(), refused(code, sentence)]);
            let outcome = launch_with_prompt(
                &*server,
                Some(&Starts(StartForm::Program)),
                7,
                PendingAgentStart {
                    resume_reference: None,
                    resume_scope: None,
                    pane_id: "w1:p1".into(),
                    kind: "claude".into(),
                    prompt: None,
                    args: Vec::new(),
                    codex_daemon: Default::default(),
                    shell: crate::agent_start::ShellStart::Plain,
                    made_worktree: None,
                    profile: None,
                },
            );
            let failure = match outcome {
                TaskAgentOutcome::Failed(failure) if !unknown => failure,
                TaskAgentOutcome::Unknown(failure) if unknown => failure,
                other => panic!("{code}: {other:?}"),
            };
            assert_eq!(failure.reason, code);
            assert_eq!(failure.detail.as_deref(), Some(sentence));
        }
    }

    /// A machine that has the agent and starts it as `0` says.
    struct Starts(StartForm);
    impl crate::node_access::NodeLink for Starts {
        fn call(
            &self,
            call: hide_node_link::protocol::Call,
            _timeout: std::time::Duration,
        ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
            match call {
                hide_node_link::protocol::Call::AgentInstalled { .. } => Ok(
                    crate::node_access::LinkAnswer::Parsed(serde_json::to_value(&self.0).unwrap()),
                ),
                other => Err(crate::node_access::LinkError::Unknown(format!("{other:?}"))),
            }
        }
    }

    /// What the engine answers after a start whose first prompt is typed: the
    /// agent ready for input under the name the task gave it, then the
    /// typing taken.
    fn typed_replies(kind: &str) -> [Reply; 2] {
        let mut ready = agent("idle");
        ready["agent"] = json!(kind);
        ready["name"] = json!(crate::fork::task_agent_name(kind, "w1:p1"));
        [reply(crate::engine::fake::delivery_agent(&ready)), ok()]
    }

    fn codex_start(prompt: &str) -> PendingAgentStart {
        PendingAgentStart {
            resume_reference: None,
            resume_scope: None,
            pane_id: "w1:p1".into(),
            kind: "codex".into(),
            prompt: Some(prompt.into()),
            args: Vec::new(),
            codex_daemon: crate::codex_launch::CodexDaemon::Unsupported,
            shell: crate::agent_start::ShellStart::Plain,
            made_worktree: None,
            profile: None,
        }
    }

    /// A start whose machine did not say how the program starts, no node to
    /// ask, carries no first prompt: the agent starts without it and the
    /// prompt is typed once, whole, after its screen takes input.
    #[test]
    fn a_first_prompt_to_a_start_no_node_answered_is_typed_after_the_screen() {
        let mut replies = vec![shell_ready(), started()];
        replies.extend(typed_replies("codex"));
        let server = server(replies);
        let prompt = "50% done, say \"hi\"\nthen stop";
        let outcome = launch_with_prompt(&*server, None, 7, codex_start(prompt));
        assert!(
            matches!(outcome, TaskAgentOutcome::Started(_)),
            "{outcome:?}"
        );
        let requests = requests_of(&server);
        assert_eq!(
            methods_of(&requests),
            [
                "pane_processes",
                "start_agent",
                "delivery_agent",
                "prompt_agent"
            ]
        );
        // The start carries no argument, so the engine is sent none.
        assert_eq!(requests[1]["params"]["args"], json!([]));
        assert_eq!(requests[3]["params"]["text"], prompt);
    }

    /// mission-115 plain-folder: agy started with a first prompt in a folder
    /// it does not trust asks its trust question first. Nothing is typed
    /// while its screen asks, whoever answers it, and the prompt is typed
    /// once, after the answer, when its screen takes input; the start
    /// carries no `-i`, which agy 1.5.19 would run behind the question.
    #[test]
    fn agys_first_prompt_waits_through_its_trust_question_and_is_typed_once() {
        let asking = || {
            let mut agent = agent("blocked");
            agent["agent"] = json!("agy");
            agent["name"] = json!(crate::fork::task_agent_name("agy", "w1:p1"));
            agent["launch_pending"] = json!(true);
            reply(crate::engine::fake::delivery_agent(&agent))
        };
        let mut replies = vec![shell_ready(), started(), asking(), asking()];
        replies.extend(typed_replies("agy"));
        let server = server(replies);
        let outcome = launch_with_prompt(
            &*server,
            Some(&Starts(StartForm::Program)),
            7,
            PendingAgentStart {
                kind: "agy".into(),
                prompt: Some("Ask me which file to create".into()),
                ..codex_start("")
            },
        );
        assert!(
            matches!(outcome, TaskAgentOutcome::Started(_)),
            "{outcome:?}"
        );
        let requests = requests_of(&server);
        assert_eq!(
            methods_of(&requests),
            [
                "pane_processes",
                "start_agent",
                "delivery_agent",
                "delivery_agent",
                "delivery_agent",
                "prompt_agent"
            ]
        );
        assert_eq!(requests[1]["params"]["args"], json!([]));
        assert_eq!(requests[5]["params"]["text"], "Ask me which file to create");
    }

    /// A first prompt whose typing lost its answer and may have landed, and
    /// one whose agent could not be read, are the start's failure on the
    /// task's surface alike, settled rather than offered again: the agent
    /// runs, and a Retry would start a second one. One the engine refused
    /// before typing anything waits in the pane's line instead, as one whose
    /// agent took no input in time does (`TaskAgentOutcome::Waiting`).
    #[test]
    fn a_first_prompt_not_confirmed_typed_settles_the_start_and_one_never_typed_waits() {
        let ready = || typed_replies("codex").into_iter().next().unwrap();
        for (case, tail, waits) in [
            (
                "refused",
                vec![ready(), refused("agent_not_ready", "not ready")],
                true,
            ),
            (
                "lost",
                vec![ready(), unanswered("the answer was lost")],
                false,
            ),
            (
                "unread",
                vec![refused("internal", "agent read failed")],
                false,
            ),
        ] {
            let mut replies = vec![shell_ready(), started()];
            replies.extend(tail);
            let server = server(replies);
            let outcome = launch_with_prompt(&*server, None, 7, codex_start("go"));
            match outcome {
                TaskAgentOutcome::Waiting(_) if waits => {}
                TaskAgentOutcome::Unknown(failure) if !waits => {
                    assert_eq!(failure.reason, "agent_start.prompt_not_typed", "{case}");
                }
                outcome => panic!("{case}: got {outcome:?}"),
            }
            let agent_prompts = requests_of(&server)
                .iter()
                .filter(|request| request["method"] == "prompt_agent")
                .count();
            assert!(agent_prompts <= 1, "{case}: typed once at most");
        }
    }

    /// The host's own git answering for a real repository on this machine.
    struct OwnHost(hide_host::serve::Env);
    impl crate::node_access::NodeLink for OwnHost {
        fn call(
            &self,
            call: hide_node_link::protocol::Call,
            _timeout: std::time::Duration,
        ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
            hide_host::serve::handle_in(call, &self.0)
                .map(crate::node_access::LinkAnswer::Parsed)
                .map_err(crate::node_access::LinkError::Refused)
        }
    }

    fn git_in(dir: &std::path::Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn commit_in(dir: &std::path::Path, name: &str) -> String {
        std::fs::write(dir.join(name), name).unwrap();
        git_in(dir, &["add", "--", name]);
        git_in(dir, &["commit", "-qm", name]);
        git_in(dir, &["rev-parse", "HEAD"])
    }

    /// A clone on `main` whose origin has moved on by one commit and been
    /// fetched, as the background fetch leaves it.
    fn clone_behind_origin(folder: &std::path::Path) -> (std::path::PathBuf, String, String) {
        let origin = folder.join("origin");
        std::fs::create_dir_all(&origin).unwrap();
        git_in(&origin, &["init", "-q", "-b", "main"]);
        git_in(&origin, &["config", "user.name", "Fixture"]);
        git_in(
            &origin,
            &["config", "user.email", "fixture@example.invalid"],
        );
        git_in(&origin, &["config", "commit.gpgsign", "false"]);
        let local_head = commit_in(&origin, "a");
        let clone = folder.join("clone");
        git_in(
            folder,
            &[
                "clone",
                "-q",
                origin.to_str().unwrap(),
                clone.to_str().unwrap(),
            ],
        );
        git_in(&clone, &["config", "user.name", "Fixture"]);
        git_in(&clone, &["config", "user.email", "fixture@example.invalid"]);
        git_in(&clone, &["config", "commit.gpgsign", "false"]);
        let fetched = commit_in(&origin, "b");
        git_in(&clone, &["fetch", "-q", "origin"]);
        assert_eq!(git_in(&clone, &["rev-parse", "main"]), local_head);
        (clone, local_head, fetched)
    }

    #[test]
    fn a_new_branch_starts_from_origin_when_the_local_base_is_only_behind_it() {
        let folder = tempfile::tempdir().unwrap();
        let (clone, _, fetched) = clone_behind_origin(folder.path());
        let host = OwnHost(hide_host::serve::Env::standalone(None));
        let root = clone.to_str().unwrap();
        // Named, and taken from the folder's own branch when none is named.
        assert_eq!(
            new_branch_start(&host, root, Some("main".into())),
            Some(fetched.clone())
        );
        assert_eq!(new_branch_start(&host, root, None), Some(fetched));
    }

    #[test]
    fn a_local_base_with_unpushed_commits_or_no_fetched_copy_is_started_from_as_given() {
        let folder = tempfile::tempdir().unwrap();
        let (clone, _, _) = clone_behind_origin(folder.path());
        let host = OwnHost(hide_host::serve::Env::standalone(None));
        let root = clone.to_str().unwrap();
        commit_in(&clone, "mine");
        assert_eq!(
            new_branch_start(&host, root, Some("main".into())),
            Some("main".into())
        );
        assert_eq!(new_branch_start(&host, root, None), None);
        git_in(&clone, &["branch", "-q", "local-only"]);
        assert_eq!(
            new_branch_start(&host, root, Some("local-only".into())),
            Some("local-only".into())
        );
        // A base only origin has starts from origin's commit.
        let origin = folder.path().join("origin");
        git_in(&origin, &["branch", "-q", "remote-only"]);
        git_in(&clone, &["fetch", "-q", "origin"]);
        assert_eq!(
            new_branch_start(&host, root, Some("remote-only".into())),
            Some(git_in(&clone, &["rev-parse", "origin/remote-only"]))
        );
        assert_eq!(
            new_branch_start(&host, root, Some("HEAD".into())),
            Some("HEAD".into())
        );
    }

    /// with-hide/hide#2634, as reported: a mission's destination that only
    /// this folder has, while the folder has another branch out at another
    /// commit. The new branch starts at the destination's commit, not at the
    /// folder's; with no destination it starts at the folder's own.
    #[test]
    fn a_local_only_destination_starts_the_branch_while_the_folder_has_another_out() {
        let folder = tempfile::tempdir().unwrap();
        let (clone, _, _) = clone_behind_origin(folder.path());
        let host = OwnHost(hide_host::serve::Env::standalone(None));
        let root = clone.to_str().unwrap();
        git_in(&clone, &["switch", "-q", "-c", "hide/base"]);
        let destination = commit_in(&clone, "destination");
        git_in(&clone, &["switch", "-q", "-c", "fix/followups", "main"]);
        let folders = commit_in(&clone, "conductor");
        assert_ne!(destination, folders);
        let start_commit = |start: Option<String>| {
            let start = start.unwrap_or_else(|| "HEAD".into());
            let place = folder
                .path()
                .join(format!("worker-{}", start.replace('/', "-")));
            git_in(
                &clone,
                &[
                    "worktree",
                    "add",
                    "-q",
                    "-b",
                    &format!("worker/{start}"),
                    place.to_str().unwrap(),
                    &start,
                ],
            );
            git_in(&place, &["rev-parse", "HEAD"])
        };
        assert_eq!(
            start_commit(new_branch_start(&host, root, Some("hide/base".into()))),
            destination
        );
        assert_eq!(start_commit(new_branch_start(&host, root, None)), folders);
    }

    #[test]
    fn a_codex_task_start_refreshes_stale_capability_from_the_node() {
        struct KitStarts(Option<bool>);
        impl crate::node_access::NodeLink for KitStarts {
            fn call(
                &self,
                call: hide_node_link::protocol::Call,
                _timeout: std::time::Duration,
            ) -> Result<crate::node_access::LinkAnswer, crate::node_access::LinkError> {
                match call {
                    hide_node_link::protocol::Call::AgentInstalled { .. } => {
                        Ok(crate::node_access::LinkAnswer::Parsed(
                            serde_json::to_value(StartForm::Program).unwrap(),
                        ))
                    }
                    hide_node_link::protocol::Call::Kit {
                        action: hide_node_link::protocol::KitAction::Status,
                        ..
                    } => Ok(json!({
                        "components": [],
                        "codex_daemon": self.0,
                    })
                    .into()),
                    other => Err(crate::node_access::LinkError::Unknown(format!("{other:?}"))),
                }
            }
        }

        let server = server(vec![shell_ready(), started()]);
        let outcome = launch_with_prompt(
            &*server,
            Some(&KitStarts(Some(true))),
            7,
            PendingAgentStart {
                resume_reference: None,
                resume_scope: None,
                pane_id: "w1:p1".into(),
                kind: "codex".into(),
                prompt: None,
                args: vec!["resume".into(), "abc".into()],
                codex_daemon: crate::codex_launch::CodexDaemon::Unsupported,
                shell: crate::agent_start::ShellStart::Plain,
                made_worktree: None,
                profile: None,
            },
        );
        assert!(
            matches!(outcome, TaskAgentOutcome::Started(_)),
            "{outcome:?}"
        );
        let start = requests_of(&server)
            .into_iter()
            .find(|req| req["method"] == "start_agent")
            .expect("start_agent call");
        assert_eq!(
            start["params"]["args"],
            json!(["--no-daemon", "resume", "abc"])
        );
    }
}

//! The safe handle hided drives the runtime through: create it, dispatch
//! events into it, read snapshot deltas out of it, and be told when it
//! changed. Every call belongs to the thread that created the handle; hided
//! keeps that thread and forwards its Axum workers' requests over a channel.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};

use crate::model::CoreOptions;
use crate::recover::lock as lock_recover;
use crate::runtime::{Runtime, validate_options};
use crate::{environment, live};

type Callback = Arc<dyn Fn() + Send + Sync>;

/// Thread-safe handle that fires the registered change callback. Cloned into
/// live worker threads so PTY and session-sync output can wake the daemon's
/// snapshot reader.
///
/// Announcements coalesce. The reader answers one by taking the whole delta,
/// so every change between an announcement and the read that answers it is
/// already carried by that read; announcing each one separately bought the
/// reader one wake and one turn waiting on the runtime mutex per PTY chunk.
#[derive(Clone)]
pub struct ChangeNotifier {
    registration: Arc<Mutex<Option<Callback>>>,
    /// True from an announcement until the read that answers it begins.
    announced: Arc<AtomicBool>,
}

impl ChangeNotifier {
    pub(crate) fn new() -> Self {
        Self {
            registration: Arc::new(Mutex::new(None)),
            announced: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn notify(&self) {
        let registration = lock_recover(&self.registration).clone();
        // Latching with nobody listening would swallow the first real
        // announcement, so an unregistered notifier stays silent and unlatched.
        let Some(registration) = registration else {
            return;
        };
        if self.announced.swap(true, Ordering::AcqRel) {
            return;
        }
        // The callback runs on whichever worker announced; a panic in it must
        // not take a PTY or session-sync thread down with it.
        let _ = catch_unwind(AssertUnwindSafe(|| registration()));
    }

    /// Called before the reader takes the runtime lock, never after.
    ///
    /// Clearing first means a change that lands while the delta is being taken
    /// announces itself again; the reader may then run once for nothing, which
    /// costs a read. Clearing afterwards would read that announcement as
    /// already delivered and leave the change on screen-invisible state until
    /// something else happened to notify.
    fn clear_announcement(&self) {
        self.announced.store(false, Ordering::Release);
    }

    fn set_callback(&self, registration: Option<Callback>) {
        *lock_recover(&self.registration) = registration;
    }

    #[cfg(test)]
    pub(crate) fn noop() -> Self {
        Self::new()
    }

    /// A notifier that runs `callback` on every announcement, as though
    /// each were read at once: for a test that waits for a worker's change
    /// rather than for time.
    #[cfg(test)]
    pub(crate) fn announcing(callback: impl Fn() + Send + Sync + 'static) -> Self {
        let notifier = Self::new();
        let announced = Arc::clone(&notifier.announced);
        notifier.set_callback(Some(Arc::new(move || {
            announced.store(false, Ordering::Release);
            callback();
        })));
        notifier
    }
}

pub struct Core {
    _delivery: Option<crate::delivery::worker::Worker>,
    _terminal_reports: Option<crate::terminal_reports::ReportPump>,
    _changes: Option<crate::changes::ChangesPump>,
    _fetch: Option<crate::fetch::FetchPump>,
    _kit: Option<crate::kit::KitPump>,
    _session_sync: Option<crate::session_sync::SessionSyncHandle>,
    _links: Option<crate::links::worker::LinkWorker>,
    _suggestions: Option<crate::suggestions::worker::SuggestionWorker>,
    _usage_ledger: Option<crate::usage_ledger::worker::Worker>,
    labels: Option<Arc<crate::labels::LabelServices>>,
    own_node: Arc<dyn crate::node_access::NodeLink>,
    runtime: Arc<Mutex<Runtime>>,
    notifier: ChangeNotifier,
    owner_thread: ThreadId,
}

impl Drop for Core {
    fn drop(&mut self) {
        self._delivery.take();
        // The bots are told first, and waited for at the end.
        let bots = { lock_recover(&self.runtime).end_desk() };
        // Reserve cancellation before any coordinator shutdown can wait: a
        // completing attachment must not enqueue input during destruction.
        let attachment_worker = { lock_recover(&self.runtime).take_attachment_worker() };
        // First, so the provider child ends with the daemon even while a
        // coordinator below waits out a slow device read: the running
        // request is cancelled and anything a worker hands in later is
        // answered as stopped (labels-in-hided B22).
        if let Some(labels) = self.labels.take() {
            labels.analyzer.shutdown();
        }
        // A kit step running on this machine's node ends the child it waits
        // on, so the kit worker below is joined without waiting it out.
        if let Some(kit) = self._kit.as_ref() {
            kit.stop();
        }
        self.own_node.close("core stopping");
        self._kit.take();
        self._usage_ledger.take();
        self._links.take();
        self._suggestions.take();
        self._terminal_reports.take();
        self._changes.take();
        self._fetch.take();
        self._session_sync.take();
        // Taken under the lock, joined outside it: a coordinator's last act is
        // to lock the runtime, so a join under the lock never returns.
        let remote_syncs = { lock_recover(&self.runtime).take_remote_syncs() };
        drop(remote_syncs);
        // After the coordinators, so no timer dials a device again: each
        // device's link ends with the core, and with it what the link owns
        // here, a WSL distribution's `wsl.exe` and the helper inside it
        // (PRD wsl-device B27). Closed outside the lock, which a link's end
        // takes to record it.
        let device_links = { lock_recover(&self.runtime).ready_device_channels() };
        for (_, link) in device_links {
            link.close("core stopping");
        }
        // A dial still running has its `ssh` killed and reaped, and a closed
        // link's is reaped after its grace; waited for outside the lock, up
        // to five seconds, since a tied `ssh` ends with this process
        // regardless.
        let attempts = { lock_recover(&self.runtime).take_device_attempts() };
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        for attempt in attempts {
            attempt.wait_ended(until.saturating_duration_since(std::time::Instant::now()));
        }
        if let Some(worker) = attachment_worker {
            let _ = worker.join();
        }
        // A Send in flight ends with the core; its comments stay unsent.
        let feedback_workers = { lock_recover(&self.runtime).take_view_feedback_workers() };
        for worker in feedback_workers {
            if worker.join().is_err() {
                crate::diagnostic!(
                    serde_json::json!({"component":"view_feedback", "kind":"worker.join_failed"})
                );
            }
        }
        // What each engine has not saved yet (a split, a name, a tab moved
        // within its settle) is on disk before the process goes: an engine
        // a worker still holds is not dropped here, so its saver would not
        // write it. Each waits outside the lock, a few seconds at most.
        let engines = { lock_recover(&self.runtime).every_engine() };
        for engine in engines {
            engine.save_now(std::time::Duration::from_secs(2));
        }
        // A layout or View tab changed just before quitting is on disk before
        // the process goes (B19).
        let views_worker = { lock_recover(&self.runtime).take_workspace_views_save_worker() };
        if let Some(worker) = views_worker
            && worker.join().is_err()
        {
            crate::diagnostic!(
                serde_json::json!({"component":"workspace_views", "kind":"save.join_failed"})
            );
        }
        let worker = { lock_recover(&self.runtime).take_state_save_worker() };
        if let Some(worker) = worker
            && worker.join().is_err()
        {
            crate::diagnostic!(
                serde_json::json!({"component":"ui_state", "kind":"save.join_failed"})
            );
        }
        // A bot's room outlives this process, so one at rest is ended before
        // it goes; one that takes longer is ended by the next start.
        if let Some(bots) = bots {
            let _ = bots.recv_timeout(std::time::Duration::from_secs(2));
        }
    }
}

/// An executor's ask for its profile, ready to run on any thread
/// ([`Core::prepare_exec_start`]): the profile and version its start was
/// checked with, and the link to the pane's machine, found under the lock.
pub struct ExecAsk {
    node: Option<std::sync::Arc<dyn crate::node_access::NodeLink>>,
    checked: crate::launch::ExecAttempt,
}

impl ExecAsk {
    /// Asks the pane's machine for the profile now (`launch::exec_start`).
    /// Blocks on that machine for at most a few seconds; never call it on
    /// the owner thread.
    pub fn ask(self) -> hide_agent_hooks::hook_request::ExecProfile {
        crate::launch::exec_start(self.node.as_deref(), &self.checked)
    }
}

/// Reads the records a page of a bot's threads still needs, off the owner
/// thread (`Runtime::desk_threads_read`).
pub(crate) type FindThreads<T = crate::model::DeskThreadsPage> =
    Box<dyn FnOnce() -> Result<T, String> + Send>;

/// A Hide Bot thread call's answer, held until the files it changed are on
/// disk: a message's thread and the index that lists it, so a Hide killed
/// right after it said it took one starts with it, and a thread delete's
/// index without its line and its removed file (review round 1, C1). The
/// owner thread hands it on and the caller waits.
pub struct DeskThreadAnswer {
    value: serde_json::Value,
    /// A bot's threads whose records are still to be read for the words a
    /// find names, which the caller reads: the answer in place of `value`.
    finding: Option<FindThreads<serde_json::Value>>,
    saving: Vec<crate::latest_file::Written>,
    /// A message's: it stands in its thread whatever its write comes to, and
    /// a turn that cannot be written ends there as failed, so a failed write
    /// is told to the log and the message is taken all the same.
    message: bool,
    /// The sessions a delete's `세션도 끝내기` ends, run once its writes are
    /// on disk (with-hide/hide#3784).
    ending: Option<crate::runtime::SessionsEnd>,
}

impl DeskThreadAnswer {
    pub(crate) fn new(
        value: serde_json::Value,
        saving: Vec<crate::latest_file::Written>,
        ending: Option<crate::runtime::SessionsEnd>,
    ) -> Self {
        Self {
            value,
            finding: None,
            saving,
            message: false,
            ending,
        }
    }

    /// The answer of a message when `message` says so ([`Self::message`]).
    pub(crate) fn of_message(self, message: bool) -> Self {
        Self { message, ..self }
    }

    /// A command the owner thread could answer without waiting for files.
    pub fn ready(value: serde_json::Value) -> Self {
        Self::new(value, Vec::new(), None)
    }

    pub(crate) fn finding<T: serde::Serialize + 'static>(read: FindThreads<T>) -> Self {
        Self {
            finding: Some(Box::new(move || {
                serde_json::to_value(read()?)
                    .map_err(|error| format!("desk_thread_encode: {error}"))
            })),
            ..Self::new(serde_json::Value::Null, Vec::new(), None)
        }
    }

    /// Blocks until every write is on disk and every session the call ends
    /// answered, never on the owner thread, and answers the call's value;
    /// `desk_thread_unsaved` when a write failed or took past the disk wait,
    /// a message's aside, which the same call asked again writes anew, and
    /// `desk_thread_sessions_not_ended` when a session did not end, which the
    /// same call asked again ends anew.
    pub fn settle(self) -> Result<serde_json::Value, String> {
        if let Some(finding) = self.finding {
            return finding();
        }
        for written in &self.saving {
            if let Err(reason) = written.wait(crate::latest_file::DISK_WAIT) {
                crate::diagnostic!(serde_json::json!({
                    "component": "desk", "kind": "desk.thread_call_unsaved", "reason": reason,
                    "message": self.message,
                }));
                if self.message {
                    continue;
                }
                return Err("desk_thread_unsaved".into());
            }
        }
        if let Some(ending) = self.ending {
            ending.run()?;
        }
        Ok(self.value)
    }
}

/// A checkout's change-list read, ready to run on any thread: it holds the
/// checkout's root and the channel to its host, found under the lock.
pub struct PreparedChanges {
    pub(crate) request: crate::changes::ChangesRequest,
    pub(crate) committed: bool,
}

impl PreparedChanges {
    /// Reads the changed files: those not committed, or, when asked for the
    /// committed group, those the branch has beyond its base. Blocks on the
    /// checkout's host. The error is the read's code (`link.not_connected`,
    /// `changes.not_a_repository`, ...); a clean tree is an empty list.
    ///
    /// `opened` is the absolute path a diff View was opened on, found among
    /// the files here because the list's paths are relative to the folder
    /// the request reads, which for a registered folder is not the checkout.
    pub fn read(self, opened: &str) -> Result<crate::model::LookChanges, String> {
        let (changes, _) = crate::changes::read(&self.request);
        if let Some(reason) = changes.unavailable_reason {
            return Err(reason);
        }
        let files = if self.committed {
            changes.committed
        } else {
            changes.entries
        };
        Ok(crate::model::LookChanges {
            opened: files.iter().position(|file| file.path == opened),
            files: files
                .into_iter()
                .map(|file| crate::model::LookChange {
                    path: file.relative_path,
                    status: file.status,
                    added: file.added_lines,
                    removed: file.removed_lines,
                })
                .collect(),
        })
    }

    /// Reads the changed lines of one file of that list, `path` as the list
    /// names it, by the read a window's diff View makes (`changes::read`):
    /// the same comparison, bound and notice, on whichever machine holds the
    /// checkout. Blocks and fails as [`Self::read`] does.
    pub fn read_diff(mut self, path: &str) -> Result<crate::model::ViewDiffSnapshot, String> {
        self.request.diffs = vec![hide_node_link::git::DiffTarget {
            path: crate::changes::absolute(&self.request.root_path, path),
            committed: self.committed,
        }];
        let (changes, _) = crate::changes::read(&self.request);
        if let Some(reason) = changes.unavailable_reason {
            return Err(reason);
        }
        changes
            .diffs
            .into_iter()
            .next()
            .ok_or_else(|| "changes.diff_missing".to_owned())
    }
}

/// One changed file's read, ready to run on any thread (`Core::prepare_pr_file`).
pub struct PreparedPrFile {
    pub(crate) node: Arc<dyn crate::node_access::NodeLink>,
    pub(crate) host: crate::code_host::Host,
    pub(crate) repository: crate::code_host::RepositoryRef,
    pub(crate) number: u32,
    pub(crate) head: String,
    pub(crate) path: String,
    /// The lines the card counts as added or removed in it at that head.
    pub(crate) counted: u32,
}

impl PreparedPrFile {
    /// Asks the pull request's host for the file's changed lines. Blocks on
    /// the host's program, which the node bounds.
    pub fn read(self) -> Result<crate::ChangedFile, crate::ChangedFileFailure> {
        let file = self.host.changed_file(
            self.node.as_ref(),
            &self.repository,
            self.number,
            &self.head,
            &self.path,
        )?;
        Ok(file.counted(self.counted))
    }
}

/// The threads a `desk_*` event that works on a thread's body names, read
/// without the lock: the one it names, or each thread box of the daemon's
/// `desk_typing`, at most the boxes the core holds as written in
/// ([`crate::model::DESK_MAX_WRITING`]; a body memory holds is not read
/// again), whose seat opens ahead
/// with the thread's conversation (mission-132); and an automation's
/// registration of a draft card the thread of its card, whose reply holds
/// it (round-3 카드, the phone's `add`). Only an event that names a Hide Bot
/// kind or `automation_add` is parsed here, and `desk_thread_seen` moves the
/// line alone.
fn desk_event_threads(bytes: &[u8]) -> Vec<u64> {
    const ADD: &[u8] = b"\"automation_add\"";
    if !bytes.windows(6).any(|window| window == b"\"desk_")
        && !bytes.windows(ADD.len()).any(|window| window == ADD)
    {
        return Vec::new();
    }
    #[derive(serde::Deserialize)]
    struct Event {
        kind: String,
        #[serde(default)]
        payload: Option<Payload>,
    }
    #[derive(serde::Deserialize)]
    struct Payload {
        #[serde(default)]
        thread: Option<u64>,
        #[serde(default)]
        boxes: Vec<Named>,
        #[serde(default)]
        card: Option<Named>,
    }
    #[derive(serde::Deserialize)]
    struct Named {
        #[serde(default)]
        thread: Option<u64>,
    }
    let Ok(event) = serde_json::from_slice::<Event>(bytes) else {
        return Vec::new();
    };
    if event.kind == "automation_add" {
        return event
            .payload
            .and_then(|payload| payload.card?.thread)
            .into_iter()
            .collect();
    }
    if !event.kind.starts_with("desk_") || event.kind == "desk_thread_seen" {
        return Vec::new();
    }
    let Some(payload) = event.payload else {
        return Vec::new();
    };
    if event.kind == "desk_typing" {
        return payload
            .boxes
            .iter()
            .filter_map(|named| named.thread)
            .take(crate::model::DESK_MAX_WRITING)
            .collect();
    }
    payload.thread.into_iter().collect()
}

/// How long `hide thread ask`, and a call or an opened thread, waits for
/// what it wrote to reach the disk before it tells the agent to ask again.
/// The command line waits longer, so this answer is the one it prints.
pub const DESK_ASK_SAVED_WITHIN: std::time::Duration = std::time::Duration::from_secs(10);

fn check_owner_thread(core: &Core, operation: &str) -> bool {
    if thread::current().id() == core.owner_thread {
        return true;
    }
    lock_recover(&core.runtime).set_error(
        "core.wrong_thread",
        format!("{operation} must run on the thread that created hide-core"),
        false,
    );
    false
}

fn notify_change(core: &Core) {
    core.notifier.notify();
}

/// `create`, `dispatch_bytes`, `snapshot_delta`, `on_change`, and `Drop`
/// belong to the thread that created the value. Axum workers talk to it
/// through an owner-thread channel in `hided`.
impl Core {
    #[cfg(test)]
    pub(crate) fn for_runtime_fixture(runtime: Arc<Mutex<Runtime>>) -> (Self, ChangeNotifier) {
        let notifier = ChangeNotifier::new();
        let own_node = lock_recover(&runtime).own_node();
        let core = Self {
            own_node,
            _terminal_reports: None,
            _changes: None,
            _fetch: None,
            _kit: None,
            _session_sync: None,
            _links: None,
            _suggestions: None,
            _usage_ledger: None,
            _delivery: None,
            labels: None,
            runtime,
            notifier: notifier.clone(),
            owner_thread: thread::current().id(),
        };
        (core, notifier)
    }

    /// `own_node` answers for the machine this core runs on (PRD
    /// core-host-node D-21); the core reaches that machine only through it.
    /// `own_engine` is the core's own engine that runs that machine's panes
    /// (`EngineHandle::own`, PRD engine-bundle-3-core-owns D-5).
    /// `devices` opens the transport to each registered device.
    /// `terminals` reaches every node's terminal service, and `reports` is
    /// what those services answer (PRD core-host-node-terminal D-05): the
    /// core decides which panes are attached and reads their state, while
    /// keys and output pass between the screen and the node beside it.
    pub fn create(
        options: CoreOptions,
        own_node: std::sync::Arc<dyn crate::node_access::NodeLink>,
        own_engine: Option<crate::engine::EngineHandle>,
        devices: std::sync::Arc<dyn crate::remote::DeviceConnector>,
        terminals: std::sync::Arc<dyn hide_node_link::terminal::TerminalRoutes>,
        reports: crate::terminal_reports::TerminalReports,
    ) -> Option<Box<Self>> {
        Self::create_with_product_analytics(
            options, own_node, own_engine, devices, terminals, reports, None,
        )
    }

    /// The daemon's optional content-free statistics transport, installed
    /// before any background router starts. Its owner must outlive this core.
    pub fn create_with_product_analytics(
        options: CoreOptions,
        own_node: Arc<dyn crate::node_access::NodeLink>,
        own_engine: Option<crate::engine::EngineHandle>,
        devices: Arc<dyn crate::remote::DeviceConnector>,
        terminals: Arc<dyn hide_node_link::terminal::TerminalRoutes>,
        reports: crate::terminal_reports::TerminalReports,
        analytics: Option<Arc<dyn crate::product_analytics::Sink>>,
    ) -> Option<Box<Self>> {
        let engine_fits = own_engine
            .as_ref()
            .is_none_or(|engine| engine.own_scope().is_some());
        if validate_options(&options).is_err() || !engine_fits {
            return None;
        }
        let environment = match options.home.as_deref() {
            Some(home) => environment::read_and_validate().with_home(home.into()),
            None => environment::read_and_validate(),
        };
        let environment_home = environment.home_path.clone();
        let usage_paths = crate::usage::UsagePaths {
            home: environment.home_path.clone(),
            claude_cwd: std::path::Path::new(&options.app_state_path)
                .parent()
                .filter(|directory| !directory.as_os_str().is_empty())
                .map(std::path::Path::to_path_buf),
            codex_home: environment.codex_home.clone(),
        };
        #[cfg(not(test))]
        if let Err(error) =
            crate::diagnostics::install(std::path::Path::new(&options.app_state_path))
        {
            crate::diagnostic!(
                serde_json::json!({"kind": "diagnostics.open_failed", "message": error.to_string()})
            );
        }
        // Before the runtime exists, so the read is never made under its lock.
        let system_language = crate::runtime::output_language::read_system_language();
        // What the import record keeps of this machine's Herdr panes, set
        // before the engine's first publish reaches the cleanup (PRD
        // engine-bundle-4-herdr-removal D-25). Read once, at the start: every
        // move or import starts the core role again, which reads it again,
        // and a workspace the engine makes meanwhile is numbered apart from the
        // engine's (D-26), so nothing the cleanup sees until then is one.
        let import_held = own_engine
            .as_ref()
            .and_then(|engine| engine.own_scope())
            .map(crate::herdr_import::held)
            .unwrap_or_default();
        // The installation whose panes this machine's engine starts, which the
        // core composes the hooks' records folder with: its embedder read it,
        // so the core keeps it rather than reaching for this process itself
        // (PRD core-host-node D-21).
        let own_install = own_engine
            .as_ref()
            .and_then(|engine| engine.own_install())
            .map(str::to_owned);
        let runtime = Arc::new(Mutex::new(Runtime::new(
            options.clone(),
            environment,
            Arc::clone(&own_node),
            devices,
        )));
        if let Some(sink) = analytics {
            lock_recover(&runtime).install_product_analytics(sink);
        }
        lock_recover(&runtime).set_system_language(system_language);
        lock_recover(&runtime).hold_import_state(import_held);
        let notifier = ChangeNotifier::new();
        lock_recover(&runtime).install_worker_context(Arc::downgrade(&runtime), notifier.clone());
        lock_recover(&runtime).set_guardrails_own_file(options.account_state_folder);
        lock_recover(&runtime).publish_own_guardrail_policy();
        lock_recover(&runtime).set_terminals(terminals);
        // A core on its own engine runs the devices it dials on it too (PRD
        // engine-bundle-3-core-owns D-22).
        if own_engine
            .as_ref()
            .and_then(|engine| engine.own_scope())
            .is_some()
        {
            lock_recover(&runtime).run_devices_on_own_engine(
                std::path::Path::new(&options.app_state_path)
                    .parent()
                    .unwrap_or(std::path::Path::new("."))
                    .to_path_buf(),
            );
        }
        // Started before anything can attach, so no report waits on it.
        let terminal_reports = match crate::terminal_reports::ReportPump::spawn(
            reports,
            Arc::downgrade(&runtime),
            notifier.clone(),
        ) {
            Ok(pump) => Some(pump),
            Err(error) => {
                lock_recover(&runtime).set_error(
                    "terminal.reports_unavailable",
                    error.to_string(),
                    true,
                );
                None
            }
        };
        let delivery_path = hide_kit::layout::delivery_store(
            std::path::Path::new(&options.app_state_path)
                .parent()
                .unwrap_or(std::path::Path::new(".")),
        );
        let delivery = match crate::delivery::worker::Worker::spawn(
            Arc::downgrade(&runtime),
            notifier.clone(),
            delivery_path,
        ) {
            Ok((worker, client)) => {
                lock_recover(&runtime).install_delivery_client(client);
                Some(worker)
            }
            Err(code) => {
                crate::diagnostic!(
                    serde_json::json!({"component":"delivery","kind":"worker.start_failed","code":code})
                );
                None
            }
        };
        // Before any coordinator starts, so the sidebar draws the last run's
        // pull request state from its first frame instead of after a `gh` pass.
        if let Some(directory) = std::path::Path::new(&options.app_state_path)
            .parent()
            .filter(|directory| !directory.as_os_str().is_empty())
        {
            // Read before the lock is taken: the file is the disk's, not the
            // runtime's.
            let store =
                crate::github_store::GithubStore::new(hide_kit::layout::github_snapshot(directory));
            let restored = store.restore();
            lock_recover(&runtime).install_github_store(store, restored);
            // Before any coordinator lays them, so a pane whose agent last
            // reported before this start keeps its connection and counts.
            let hook_facts = crate::agent_hooks::facts::HookFacts::restore(
                hide_kit::layout::hook_facts(directory),
                || {
                    environment_home.as_deref().map_or_else(Vec::new, |home| {
                        // The records the daemon's own hooks wrote, in the
                        // folder this daemon's state folder keeps them in,
                        // composed with the installation whose panes it starts
                        // by the one rule the hooks and the node share.
                        // A route that does not resolve seeds nothing, and
                        // the diagnosis says why it could not (engineering
                        // rule 4).
                        let records = hide_agent_hooks::route::records_of_state(
                            home,
                            Some(directory),
                            own_install.as_deref(),
                        );
                        match records {
                            Ok(records) => hide_agent_hooks::counters::every_pane_in(
                                &records,
                                crate::agent_hooks::facts::PANE_LIMIT,
                            ),
                            Err(error) => {
                                crate::diagnostic!(serde_json::json!({
                                    "component": "agent_hooks",
                                    "kind": "records.unreadable",
                                    "cause": format!("the hooks' records folder could not be read: {error}"),
                                }));
                                Vec::new()
                            }
                        }
                    })
                },
            );
            lock_recover(&runtime).install_hook_facts(hook_facts);
            let composers = crate::composer_store::ComposerStore::new(
                hide_kit::layout::composer_marks(directory),
            );
            let marks = composers.restore(crate::links::now_ms());
            lock_recover(&runtime).install_composer_store(composers, marks);
            let checks = crate::composer_checks::ComposerChecks::new(
                hide_kit::layout::composer_checks(directory),
            );
            let restored = checks.restore();
            lock_recover(&runtime).install_composer_checks(checks, restored);
            use crate::mission_store::{MissionFiles, MissionStore, Restored};
            let missions = MissionStore::new(directory);
            let mut restored = missions.restore();
            let files = MissionFiles::new(
                missions.dir().to_path_buf(),
                match &restored {
                    Restored::Read(book) => Some(book),
                    _ => None,
                },
            );
            let events = crate::mission_events::MissionEventStore::with_book(
                hide_kit::layout::mission_histories(directory),
                files,
            );
            events.announce_stills(notifier.clone());
            let logs = match &restored {
                Restored::Read(book) | Restored::Moving(book) => {
                    if let Restored::Read(book) = &restored {
                        missions.sweep(book);
                    }
                    // A shelved mission keeps its history on disk; only the
                    // missions held whole read theirs.
                    events.sweep(
                        book.missions
                            .iter()
                            .map(|mission| mission.id.as_str())
                            .chain(book.shelved.iter().map(|line| line.id.as_str())),
                    );
                    let ids = book.missions.iter().map(|mission| mission.id.as_str());
                    if matches!(&restored, Restored::Moving(_)) {
                        events.restore_legacy(&hide_kit::layout::mission_events(directory), ids)
                    } else {
                        Ok(events.restore(ids))
                    }
                }
                _ => Ok(std::collections::HashMap::new()),
            };
            let logs = logs.unwrap_or_else(|reason| {
                restored = Restored::Unreadable(reason);
                std::collections::HashMap::new()
            });
            let moving = matches!(restored, Restored::Moving(_));
            // Desk's bots and threads, before the lock (D-17).
            let desk = crate::desk::restore(directory);
            let desk_commands = crate::agent_commands::AgentCommandsStore::with_legacy(
                hide_kit::layout::agent_commands(directory),
                hide_kit::layout::desk_commands(directory),
            );
            let desk_commands_restored = desk_commands.restore();
            let input_queue =
                crate::input_queue::InputQueueStore::new(hide_kit::layout::input_queue(directory));
            let input_queue_restored = input_queue.restore();
            let (access, access_restored) =
                crate::runtime::access::restore(hide_kit::layout::access_store(directory));
            let (automations, automations_restored, zone) = crate::runtime::automations::restore(
                hide_kit::layout::automations_store(directory),
            );
            let mut guard = lock_recover(&runtime);
            guard.install_mission_store(missions, restored);
            guard.install_mission_events(events, logs);
            // The book read from the file of builds before the folder is
            // moved into it now, not at its first change.
            if moving {
                guard.save_missions();
            }
            guard.install_desk_store(desk);
            guard.install_agent_commands(desk_commands, desk_commands_restored);
            guard.install_input_queue(input_queue, input_queue_restored);
            guard.install_access_store(access, access_restored);
            guard.install_automations_store(automations, automations_restored, zone);
            drop(guard);
        }
        // Before any coordinator starts, because each builds its label worker
        // on these, and before the kit runs, because the plugin state the
        // store imports once is what the kit's retirement deletes.
        // Taken before the match: a guard in its scrutinee would be held
        // through the arms, which lock the runtime again.
        let (usage_gate, ai_usage, ai_profiles) = {
            let runtime = lock_recover(&runtime);
            (
                runtime.usage_gate(),
                runtime.ai_usage(),
                runtime.ai_profiles(),
            )
        };
        // The labels run on the logins of the machine each item is placed
        // on: the core's own unless the operator chose a device's.
        let label_machines = crate::ai::AiMachines {
            own: Arc::clone(&own_node),
            devices: crate::runtime::device_links(Arc::downgrade(&runtime)),
            profiles: ai_profiles,
        };
        let labels = match crate::labels::LabelServices::start(
            std::path::Path::new(&options.app_state_path)
                .parent()
                .filter(|directory| !directory.as_os_str().is_empty()),
            environment_home.clone(),
            Arc::downgrade(&runtime),
            &options.node_id,
            label_machines,
            usage_gate,
            ai_usage,
        ) {
            Ok(services) => {
                let services = Arc::new(services);
                lock_recover(&runtime).install_label_services(Arc::clone(&services));
                Some(services)
            }
            Err(message) => {
                crate::diagnostic!(
                    serde_json::json!({"component":"labels","kind":"services.start_failed","message":message})
                );
                None
            }
        };
        // Before any coordinator, so the first catalog and GitHub answers
        // reach it.
        let links = match crate::runtime::links::spawn_worker(&runtime, notifier.clone()) {
            Ok(worker) => {
                if let Some(labels) = labels.as_ref() {
                    *lock_recover(&labels.ledger) = Some(worker.client());
                }
                Some(worker)
            }
            Err(message) => {
                crate::diagnostic!(
                    serde_json::json!({"component":"links","kind":"worker.start_failed","message":message})
                );
                None
            }
        };
        let suggestions = match crate::runtime::suggestions::spawn_worker(
            &runtime,
            notifier.clone(),
        ) {
            Ok(worker) => {
                // What a judged turn hands on (its missed problems, its
                // improvements, its failed tools and the sessions it saw)
                // reaches the suggestion records through this client, as its
                // record reaches the links worker above.
                if let Some(labels) = labels.as_ref() {
                    *lock_recover(&labels.suggestions) = Some(worker.client());
                }
                Some(worker)
            }
            Err(message) => {
                crate::diagnostic!(
                    serde_json::json!({"component":"suggestions","kind":"worker.start_failed","message":message})
                );
                None
            }
        };
        // The engine's session is keyed by the folder it stands for
        // (`hide_kit::layout::engine_dir`).
        let session_sync = own_engine.and_then(|own_engine| {
            let scope = own_engine.own_scope()?.to_string_lossy().into_owned();
            live::install(
                &runtime,
                notifier.clone(),
                Arc::clone(&own_node),
                own_engine.shared(),
                &scope,
                usage_paths,
            )
        });
        if lock_recover(&runtime).connect_registered_devices() {
            notifier.notify();
        }
        // History reads through each checkout's own host, so it runs whether
        // or not this machine has an engine session.
        let changes =
            match crate::changes::ChangesPump::spawn(Arc::downgrade(&runtime), notifier.clone()) {
                Ok(pump) => Some(pump),
                Err(error) => {
                    lock_recover(&runtime).set_error(
                        "changes.reader_unavailable",
                        error.to_string(),
                        true,
                    );
                    None
                }
            };
        // The background fetch asks each repository's own node, so it runs
        // whether or not this machine has an engine session.
        let fetch = match crate::fetch::FetchPump::spawn(Arc::downgrade(&runtime), notifier.clone())
        {
            Ok(pump) => Some(pump),
            Err(error) => {
                lock_recover(&runtime).set_error("fetch.pump_unavailable", error.to_string(), true);
                None
            }
        };
        // This machine's install kit runs on its own node.
        lock_recover(&runtime).queue_local_kit_launch();
        let kit = match crate::kit::KitPump::spawn(
            Arc::downgrade(&runtime),
            notifier.clone(),
            Arc::clone(&own_node),
            options.node_id.clone(),
        ) {
            Ok(pump) => {
                lock_recover(&runtime).set_local_kit_running(true);
                Some(pump)
            }
            Err(error) => {
                lock_recover(&runtime).set_local_kit_unavailable(
                    crate::model::KitUnavailable::InstallerUnavailable,
                    &format!("Hide could not start its installer: {error}"),
                );
                None
            }
        };
        let usage_ledger =
            match crate::runtime::usage_ledger::spawn_worker(&runtime, notifier.clone()) {
                Ok(worker) => Some(worker),
                Err(code) => {
                    crate::diagnostic!(
                        serde_json::json!({"component":"usage_ledger", "kind":code})
                    );
                    let value = crate::usage::consumption::Publication::prepare(
                        crate::usage_ledger::worker::Report {
                            projection: None,
                            projects: Default::default(),
                            progress: Vec::new(),
                            failure: Some(code),
                            price_failure: None,
                            devices: Vec::new(),
                            own: Default::default(),
                        },
                        crate::links::now_ms(),
                    );
                    lock_recover(&runtime).ingest_ledger(value);
                    None
                }
            };
        Some(Box::new(Core {
            _delivery: delivery,
            _terminal_reports: terminal_reports,
            _changes: changes,
            _fetch: fetch,
            _kit: kit,
            own_node,
            _session_sync: session_sync,
            _links: links,
            _suggestions: suggestions,
            _usage_ledger: usage_ledger,
            labels,
            runtime,
            notifier,
            owner_thread: thread::current().id(),
        }))
    }

    /// Dispatches an event that is no screen's choice: the daemon's own, a
    /// tool's, or a client's that moves no part of the operator's look.
    /// Whatever it moves of the look stays on the screen the look was chosen
    /// on.
    pub fn dispatch_bytes(&self, bytes: &[u8]) -> bool {
        self.dispatch_bytes_on(bytes, None)
    }

    /// Sends one trusted daemon input and completes it separately from the
    /// display snapshot. `reply` must be nonblocking; no I/O runs under the
    /// runtime lock. A coalesced snapshot cannot erase this request's answer.
    pub fn send_thread_input(
        &self,
        kind: &str,
        payload: serde_json::Value,
        reply: impl Fn(Result<crate::model::ThreadInputState, &'static str>) + Send + Sync + 'static,
    ) {
        if !check_owner_thread(self, "thread_input") {
            reply(Err("unavailable"));
            return;
        }
        let reply: crate::runtime::ThreadInputReply = Arc::new(reply);
        let mut runtime = lock_recover(&self.runtime);
        let changed = match kind {
            "session_thread_input" => {
                match serde_json::from_value::<crate::runtime::ThreadInputPayload>(payload) {
                    Ok(payload) => runtime.send_session_thread_input_answered(payload, Some(reply)),
                    Err(_) => {
                        reply(Err("invalid_request"));
                        false
                    }
                }
            }
            "session_thread_switch" => {
                match serde_json::from_value::<crate::runtime::ThreadSwitchPayload>(payload) {
                    Ok(payload) => runtime.switch_session_thread_answered(payload, Some(reply)),
                    Err(_) => {
                        reply(Err("invalid_request"));
                        false
                    }
                }
            }
            "session_asks_answer" => {
                match serde_json::from_value::<crate::runtime::AsksAnswerPayload>(payload) {
                    Ok(payload) => runtime.answer_session_asks_answered(payload, Some(reply)),
                    Err(_) => {
                        reply(Err("invalid_request"));
                        false
                    }
                }
            }
            "session_asks_take_back" => {
                match serde_json::from_value::<crate::runtime::AsksTakeBackPayload>(payload) {
                    Ok(payload) => runtime.take_back_asks_answers(payload, Some(&reply)),
                    Err(_) => {
                        reply(Err("invalid_request"));
                        false
                    }
                }
            }
            "session_thread_interrupt" => {
                match serde_json::from_value::<crate::runtime::ThreadInterruptPayload>(payload) {
                    Ok(payload) => runtime.interrupt_session_thread_answered(payload, Some(reply)),
                    Err(_) => {
                        reply(Err("invalid_request"));
                        false
                    }
                }
            }
            _ => {
                reply(Err("invalid_request"));
                false
            }
        };
        drop(runtime);
        if changed {
            notify_change(self);
        }
    }

    /// Dispatches a window's or a view's event sent from `screen`, which is
    /// where whatever it chooses of the operator's look is chosen
    /// (`docs/status-model.md`, Hide owns the read axis).
    pub fn dispatch_bytes_from(&self, bytes: &[u8], screen: crate::LookScreen) -> bool {
        self.dispatch_bytes_on(bytes, Some(screen))
    }

    fn dispatch_bytes_on(&self, bytes: &[u8], screen: Option<crate::LookScreen>) -> bool {
        if !check_owner_thread(self, "dispatch") {
            notify_change(self);
            return false;
        }
        // A Hide Bot event naming a thread whose body is not in memory
        // reads it off the lock first, and the event's hold takes it in.
        let reads: Vec<_> = desk_event_threads(bytes)
            .into_iter()
            .filter_map(|thread| lock_recover(&self.runtime).desk_thread_to_load(Some(thread)))
            .map(Self::desk_thread_read)
            .collect();
        let (changed, retired_syncs) = {
            let mut runtime = lock_recover(&self.runtime);
            for read in reads {
                runtime.desk_thread_read_in(Some(read));
            }
            let changed = match screen {
                Some(screen) => runtime.dispatch_json_from(bytes, screen),
                None => runtime.dispatch_json(bytes),
            };
            (changed, runtime.take_retired_remote_syncs())
        };
        drop(retired_syncs);
        if changed {
            notify_change(self);
        }
        changed
    }

    pub fn prepare_delivery(
        &self,
        device: &str,
        caller: &str,
        expected: &crate::workspace_control::Context,
        hint: Option<&str>,
        command: crate::delivery::Command,
    ) -> Result<crate::delivery::worker::Prepared, String> {
        if !check_owner_thread(self, "delivery.prepare") {
            return Err("delivery_unavailable".into());
        }
        lock_recover(&self.runtime).prepare_delivery(device, caller, expected, hint, command)
    }

    /// A letter a guest's node kept while this core was away, as the
    /// command its sender would have run (`Runtime::prepare_kept_letter`).
    pub fn prepare_kept_letter(
        &self,
        device: &str,
        pane: &str,
        terminal: &str,
        command: crate::delivery::Command,
    ) -> Result<crate::delivery::worker::KeptLetter, String> {
        if !check_owner_thread(self, "delivery.prepare_kept") {
            return Err("delivery_unavailable".into());
        }
        lock_recover(&self.runtime).prepare_kept_letter(device, pane, terminal, command)
    }

    /// Gives the core its connection to the other machines' cores (PRD
    /// device-connect-iroh D-72), once, at the daemon's start.
    pub fn set_core_link(&self, link: Arc<dyn crate::core_calls::CoreLink>) {
        lock_recover(&self.runtime).set_core_link(link);
    }

    /// The letters this core's agents wrote that wait to go to the core of
    /// machine `key` (`Runtime::core_outbox`).
    pub fn core_outbox(&self, key: &str) -> crate::core_calls::Outbox {
        if !check_owner_thread(self, "core_calls.outbox") {
            return crate::core_calls::Outbox::default();
        }
        lock_recover(&self.runtime).core_outbox(key)
    }

    /// A letter the core of machine `key` sent for one of its agents
    /// (`Runtime::prepare_core_letter`).
    pub fn prepare_core_letter(
        &self,
        key: &str,
        letter: crate::core_calls::Letter,
    ) -> Result<crate::core_calls::Taking, String> {
        if !check_owner_thread(self, "core_calls.letter") {
            return Err("delivery_unavailable".into());
        }
        lock_recover(&self.runtime).prepare_core_letter(key, letter)
    }

    /// What the core of machine `key` answered for this core's letter `id`
    /// (`Runtime::core_letter_answered`).
    pub fn core_letter_answered(
        &self,
        key: &str,
        id: &str,
        outcome: crate::core_calls::Outcome,
    ) -> Option<crate::core_calls::Settle> {
        if !check_owner_thread(self, "core_calls.answered") {
            return None;
        }
        lock_recover(&self.runtime).core_letter_answered(key, id, outcome)
    }

    /// A read or a start the core of machine `key` asked for one of its
    /// agents (`Runtime::prepare_core_call`).
    pub fn prepare_core_call(
        &self,
        key: &str,
        from: &crate::core_calls::Party,
        asked: crate::core_calls::Asked,
    ) -> Result<crate::core_calls::Call, String> {
        if !check_owner_thread(self, "core_calls.call") {
            return Err("delivery_unavailable".into());
        }
        let mut call = lock_recover(&self.runtime).prepare_core_call(key, from, asked)?;
        if let crate::core_calls::Call::Pane(prepared) = &mut call {
            prepared.runtime = std::sync::Arc::downgrade(&self.runtime);
        }
        Ok(call)
    }

    /// This machine's settings for machine `key` to copy (mission-121),
    /// answered only to a machine this one holds an active grant to open.
    pub fn core_settings(&self, key: &str) -> Result<serde_json::Value, String> {
        if !check_owner_thread(self, "core_calls.settings") {
            return Err("delivery_unavailable".into());
        }
        lock_recover(&self.runtime).core_settings(key)
    }

    /// Machine `key` asks for this machine's store of skills and MCP
    /// servers to take in (mission-121): answered only to a machine this
    /// one holds an active grant to open, and read on this machine's own kit
    /// worker; the caller waits for it off this thread
    /// ([`crate::core_calls::StoreRead::run`]).
    pub fn core_store(&self, key: &str) -> Result<crate::core_calls::StoreRead, String> {
        if !check_owner_thread(self, "core_calls.store") {
            return Err("delivery_unavailable".into());
        }
        let answered = lock_recover(&self.runtime).ask_store_export(key)?;
        Ok(crate::core_calls::StoreRead {
            key: key.to_owned(),
            answered,
        })
    }

    /// Machine `key` asks for this machine's usage days: answered only to a
    /// machine that holds an active grant to open this one; the caller
    /// builds the answer off this thread ([`crate::core_calls::UsageRead::run`]).
    pub fn core_usage(&self, key: &str) -> Result<crate::core_calls::UsageRead, String> {
        if !check_owner_thread(self, "core_calls.usage") {
            return Err("delivery_unavailable".into());
        }
        lock_recover(&self.runtime).core_usage(key)
    }

    /// One call hided makes for an external tool (PRD
    /// hide-external-control): its request, status, leave, its key's proof
    /// or a command's check, under one short lock; the list is saved by its
    /// own thread, and the screens are told when the section moved.
    pub fn access(&self, call: crate::access::Call) -> Result<serde_json::Value, String> {
        if !check_owner_thread(self, "access.call") {
            return Err("access_unavailable".into());
        }
        let (answer, changed) = lock_recover(&self.runtime).access_call(call);
        if changed {
            notify_change(self);
        }
        answer
    }

    /// One call on the automations (PRD automations B10): the CLI's
    /// `hide automation`, a form's preview, or a phone's run and pause.
    /// One change under one short lock; the book is saved by its own thread
    /// and the screens are told when the section moved.
    pub fn automation(&self, call: crate::automations::Call) -> Result<serde_json::Value, String> {
        self.automation_from(call, None)
    }

    /// The automation screen's call sent from `screen`, where whatever it
    /// chooses of the operator's look is chosen (`Runtime::on_screen`); none
    /// for a tool's or a phone's.
    pub fn automation_from(
        &self,
        call: crate::automations::Call,
        screen: Option<crate::LookScreen>,
    ) -> Result<serde_json::Value, String> {
        self.automation_with(call, screen, None)
    }

    /// The call of a `hide automation` command and its pane capability's id
    /// `caller`: a bot's seat (`hide:desk:<grant>`) makes a bot automation
    /// from its thread and reports its thread's run (round-3).
    pub fn automation_with(
        &self,
        call: crate::automations::Call,
        screen: Option<crate::LookScreen>,
        caller: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        if !check_owner_thread(self, "automation.call") {
            return Err("automations_unavailable".into());
        }
        // A draft card a registration names is read from its reply, whose
        // thread's body is read in off the lock first (round-3 카드).
        let card = match &call {
            crate::automations::Call::Add(draft) => draft.card.as_ref().map(|card| card.thread),
            _ => None,
        };
        let read = card.and_then(|thread| self.desk_thread_begin_call(Some(thread)));
        let (answer, changed) = {
            let mut runtime = lock_recover(&self.runtime);
            let loaded = runtime.desk_thread_read_in(read);
            let answered =
                runtime.on_screen(screen, |runtime| runtime.automation_call_by(call, caller));
            if card.is_some() {
                runtime.desk_thread_end_call(loaded);
            }
            answered
        };
        if changed {
            notify_change(self);
        }
        answer
    }

    /// Whether any automation is on, which hided reads every second for its
    /// idle exit (PRD automations D-19) without taking the runtime lock.
    pub fn automations_on(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        lock_recover(&self.runtime).automations_on()
    }

    /// Whether a bot is at work (a turn, a card that waits, or work it left
    /// running), read for the idle exit as [`Self::automations_on`] is.
    pub fn bots_at_work(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        lock_recover(&self.runtime).bots_at_work()
    }

    /// Standing bot connections and pending invite deadline, watched by the
    /// relay supervisor and bot door without waiting on the owner thread.
    pub fn bot_relay_demand(&self) -> tokio::sync::watch::Receiver<crate::access::BotRelayDemand> {
        lock_recover(&self.runtime).bot_relay_demand()
    }

    /// Runs a Conductor's `hide mission` command (PRD
    /// software-factory-conductor D-23): one change under the lock, saved
    /// by the mission store's own thread.
    /// A call on Hide Bot's threads (`desk_thread_call`, `hide thread`):
    /// the body of the thread it names is read off the lock first, then
    /// the call is answered under it.
    pub fn desk_thread_call(
        &self,
        call: crate::model::DeskThreadCall,
        surface: crate::product_analytics::ActiveSurface,
    ) -> Result<DeskThreadAnswer, String> {
        if !check_owner_thread(self, "desk.thread_call") {
            return Err("desk_thread_unavailable".into());
        }
        if let crate::model::DeskThreadCall::Threads(read) = &call {
            let read = lock_recover(&self.runtime).desk_threads_read(read)?;
            return Ok(DeskThreadAnswer::finding(read));
        }
        if let crate::model::DeskThreadCall::Find(find) = &call {
            let read = lock_recover(&self.runtime).desk_find_words(find.thread, &find.term);
            return Ok(DeskThreadAnswer::finding(Box::new(read)));
        }
        let thread = lock_recover(&self.runtime).desk_thread_call_target(&call);
        let message = matches!(&call, crate::model::DeskThreadCall::Send(_));
        let read = self.desk_thread_begin_call(thread);
        let (value, changed, saving) = {
            let mut runtime = lock_recover(&self.runtime);
            let loaded = runtime.desk_thread_read_in(read);
            let window = if let crate::model::DeskThreadCall::Read(request) = &call
                && let Some(load) =
                    runtime.desk_history(thread, request, crate::model::DESK_THREAD_PAGE_BYTES)
            {
                drop(runtime);
                let page = load();
                runtime = lock_recover(&self.runtime);
                Some(page)
            } else {
                None
            };
            let initial = if let Some(load) = runtime.desk_initial(&call) {
                drop(runtime);
                let initial = load();
                runtime = lock_recover(&self.runtime);
                Some(initial)
            } else {
                None
            };
            let answered = runtime.desk_thread_call_prepared(call, surface, window, initial);
            runtime.desk_thread_end_call(loaded);
            let ending = runtime.desk_take_sessions_end();
            let (value, changed, saving) = answered?;
            (value, changed, (saving, ending))
        };
        if changed {
            notify_change(self);
        }
        let (saving, ending) = saving;
        Ok(DeskThreadAnswer::new(value, saving, ending).of_message(message))
    }

    /// `hide thread list|read` (D-05) and an outside connection's `hide bot
    /// list|read` (PRD external-connections B8, B9), which `caller` names:
    /// the thread a read names is read off the lock first; nothing changes.
    pub fn desk_thread_command(
        &self,
        device: &str,
        caller: &str,
        command: &crate::model::DeskThreadCommand,
    ) -> Result<DeskThreadAnswer, String> {
        if !check_owner_thread(self, "desk.thread_command") {
            return Err("desk_thread_unavailable".into());
        }
        if matches!(command, crate::model::DeskThreadCommand::Search { .. }) {
            return lock_recover(&self.runtime).desk_thread_search(device, caller, command);
        }
        let read = self
            .desk_thread_begin_call(crate::runtime::Runtime::desk_thread_command_target(command));
        let mut runtime = lock_recover(&self.runtime);
        let loaded = runtime.desk_thread_read_in(read);
        let window = if let Some(load) = runtime.desk_command_history(caller, command) {
            drop(runtime);
            let page = load();
            runtime = lock_recover(&self.runtime);
            Some(page)
        } else {
            None
        };
        let answer = runtime.desk_thread_command_prepared(caller, command, window);
        runtime.desk_thread_end_call(loaded);
        answer.map(DeskThreadAnswer::ready)
    }

    /// An outside connection's post or reply (`hide bot send|reply`, PRD
    /// external-connections B6, B7), `caller` naming the connection: a
    /// window's send with the connection as its author, its files committed
    /// by hided after its `check` as a window's are.
    pub fn desk_thread_talk(
        &self,
        caller: &str,
        send: crate::model::DeskThreadSend,
    ) -> Result<DeskThreadAnswer, String> {
        if !check_owner_thread(self, "desk.thread_talk") {
            return Err("desk_thread_unavailable".into());
        }
        let read = self.desk_thread_begin_call(send.thread);
        let (value, changed, saving) = {
            let mut runtime = lock_recover(&self.runtime);
            let loaded = runtime.desk_thread_read_in(read);
            let answered = runtime.desk_thread_talk(caller, send);
            runtime.desk_thread_end_call(loaded);
            answered?
        };
        if changed {
            notify_change(self);
        }
        Ok(DeskThreadAnswer::new(value, saving, None).of_message(true))
    }

    /// The thread a Desk seat caller runs in, the window its conversation
    /// was last asked over with the hotkey (`hide app`'s default window)
    /// and the turn it runs, in the order its turns started.
    pub fn desk_caller_conversation(
        &self,
        caller: &str,
    ) -> Option<crate::model::DeskCallerConversation> {
        let runtime = lock_recover(&self.runtime);
        Some(crate::model::DeskCallerConversation {
            thread: runtime.desk_caller_thread(caller)?,
            picked: runtime.desk_caller_picked(caller).cloned(),
            turn: runtime.desk_caller_turn(caller),
        })
    }

    /// A bot opens or stops its own work. Read archived context and wait
    /// for the durable result outside the runtime lock.
    pub fn desk_delegate(
        &self,
        device: &str,
        caller: &str,
        command: &crate::model::DeskThreadCommand,
    ) -> Result<serde_json::Value, String> {
        if !check_owner_thread(self, "desk.delegate") {
            return Err("desk_thread_unavailable".into());
        }
        // A call speaks in a thread whose words may be away: they are read
        // in off the lock first, as a thread command's are (PRD
        // bot-to-bot-talk 3).
        let target = match command {
            crate::model::DeskThreadCommand::Call { thread, .. } => {
                lock_recover(&self.runtime).desk_talk_target(device, caller, *thread)
            }
            _ => None,
        };
        let read = target.and_then(|target| self.desk_thread_begin_call(Some(target)));
        let loaded = target.map(|_| lock_recover(&self.runtime).desk_thread_read_in(read));
        let prepare = lock_recover(&self.runtime).desk_prepare_work(device, caller, command);
        let applied = prepare.and_then(|prepare| {
            let prepared = prepare()?;
            lock_recover(&self.runtime).desk_apply_work(device, caller, command, prepared)
        });
        if target.is_some() {
            lock_recover(&self.runtime).desk_thread_end_call(loaded.flatten());
        }
        // A refusal may still have moved a thread (a used-up call is held
        // and its last turn handed), which the screens hear of as well.
        notify_change(self);
        let (answer, written) = applied?;
        if let Some(written) = written {
            written
                .wait(DESK_ASK_SAVED_WITHIN)
                .map_err(|_| "desk_thread_unsaved".to_owned())?;
        }
        Ok(answer)
    }

    /// `hide thread call` from a bot at work here for a thread of another
    /// device (PRD bot-other-device): that device's core owns the thread and
    /// its count, so it is asked, off this thread
    /// ([`crate::runtime::AskedCall::run`]). None for a call this core counts.
    pub fn desk_asked_call(
        &self,
        device: &str,
        caller: &str,
        command: &crate::model::DeskThreadCommand,
    ) -> Option<Result<crate::runtime::AskedCall, String>> {
        if !check_owner_thread(self, "desk.asked_call") {
            return Some(Err("desk_thread_unavailable".into()));
        }
        lock_recover(&self.runtime).desk_asked_call(device, caller, command)
    }

    /// The bot at work on device `key` for a thread here calls a bot in it
    /// (`hide_peer_protocol::bots::Call`): counted here, and answered once it
    /// is on disk ([`DeskThreadAnswer::settle`]).
    pub fn core_bot_call(
        &self,
        key: &str,
        call: serde_json::Value,
    ) -> Result<DeskThreadAnswer, String> {
        if !check_owner_thread(self, "core_calls.bot_call") {
            return Err("desk_thread_unavailable".into());
        }
        let call: hide_peer_protocol::bots::Call =
            serde_json::from_value(call).map_err(|_| "invalid_request".to_owned())?;
        let target = lock_recover(&self.runtime)
            .desk_away_thread(key, &call.seat)
            .map(|(thread, _)| thread);
        let called = self.desk_with_words(target, |runtime| runtime.desk_away_called(key, &call));
        // A refusal may still have moved the thread, as a call here does.
        notify_change(self);
        let (value, written) = called?;
        Ok(DeskThreadAnswer::new(
            value,
            written.into_iter().collect(),
            None,
        ))
    }

    /// What of this machine's bots waits to go to the core of machine `key`
    /// (PRD bot-other-device). `granted` is what [`Self::bot_message`] takes:
    /// nothing a bot did here for a machine goes to one that may not open
    /// this one now.
    pub fn bot_outbox(&self, key: &str, granted: bool) -> crate::core_calls::BotOutbox {
        if !check_owner_thread(self, "core_calls.bot_outbox") {
            return crate::core_calls::BotOutbox::default();
        }
        lock_recover(&self.runtime).desk_bot_outbox(key, granted)
    }

    /// Takes in a message about bots of the core of machine `key`; its
    /// answer is written once what it changed is on disk
    /// ([`crate::core_calls::BotTaking::settle`]). `granted` is whether this
    /// machine's record of its grants lets that machine open it now, which
    /// the paired machines' list may say later.
    pub fn bot_message(
        &self,
        key: &str,
        granted: bool,
        message: hide_peer_protocol::core::CoreMessage,
    ) -> crate::core_calls::BotTaking {
        let id = message.bot_message_id().unwrap_or_default().to_owned();
        if !check_owner_thread(self, "core_calls.bot_message") {
            return crate::core_calls::BotTaking {
                id,
                taken: Some(Err("desk_thread_unavailable".into())),
            };
        }
        let target = lock_recover(&self.runtime).desk_bot_message_thread(key, &message);
        let taken = self.desk_with_words(target, |runtime| {
            runtime.desk_bot_message(key, granted, &message)
        });
        notify_change(self);
        crate::core_calls::BotTaking { id, taken }
    }

    /// Runs `with` on the runtime with thread `target`'s words in memory,
    /// read in off the lock first.
    fn desk_with_words<T>(
        &self,
        target: Option<u64>,
        with: impl FnOnce(&mut crate::runtime::Runtime) -> T,
    ) -> T {
        let read = target.and_then(|target| self.desk_thread_begin_call(Some(target)));
        let loaded = target.map(|_| lock_recover(&self.runtime).desk_thread_read_in(read));
        let done = with(&mut lock_recover(&self.runtime));
        if target.is_some() {
            lock_recover(&self.runtime).desk_thread_end_call(loaded.flatten());
        }
        done
    }

    /// `hide thread ask` (PRD Hide Bot 2 B18): the caller's thread asks the
    /// operator; the runtime refuses any caller but a Hide Bot thread's
    /// agent in its seat.
    pub fn desk_thread_ask(
        &self,
        device: &str,
        caller: &str,
        command: &crate::model::DeskThreadCommand,
    ) -> Result<serde_json::Value, String> {
        if !check_owner_thread(self, "desk.thread_ask") {
            return Err("desk_thread_unavailable".into());
        }
        let crate::model::DeskThreadCommand::Ask {
            question,
            options,
            pane,
            thread,
            no_result,
        } = command
        else {
            return Err("invalid_request".into());
        };
        if !command.valid() {
            return Err("invalid_request".into());
        }
        // A question asked in another thread, the one a guest takes part in
        // or the one a room's bot names, needs that thread's words in
        // memory: read in off the lock first, as a call's are.
        let target = lock_recover(&self.runtime).desk_talk_target(device, caller, *thread);
        let read = target.and_then(|target| self.desk_thread_begin_call(Some(target)));
        let loaded = target.map(|_| lock_recover(&self.runtime).desk_thread_read_in(read));
        let asked = lock_recover(&self.runtime).desk_thread_ask_in(
            device,
            caller,
            (question, options),
            pane.as_deref(),
            *thread,
            *no_result,
        );
        if target.is_some() {
            lock_recover(&self.runtime).desk_thread_end_call(loaded.flatten());
        }
        let (answer, written) = asked?;
        notify_change(self);
        // The agent is told it asked once the index holding the question is
        // on disk, off the lock; a question cut before it is asked again.
        if let Some(written) = written {
            written
                .wait(DESK_ASK_SAVED_WITHIN)
                .map_err(|_| "desk_ask_unsaved".to_owned())?;
        }
        Ok(answer)
    }

    /// `hide thread answer`: a bot's main conversation passes the operator's
    /// words of the message it answers now to a question that waits over its
    /// box; the runtime reads those words and refuses any other caller or turn.
    pub fn desk_thread_answer(
        &self,
        device: &str,
        caller: &str,
        (thread, item, said): (u64, u64, Option<u64>),
    ) -> Result<serde_json::Value, String> {
        if !check_owner_thread(self, "desk.thread_answer") {
            return Err("desk_thread_unavailable".into());
        }
        let read = self.desk_thread_begin_call(Some(thread));
        let answered = {
            let mut runtime = lock_recover(&self.runtime);
            let loaded = runtime.desk_thread_read_in(read);
            let answered = runtime.desk_thread_answer(device, caller, (thread, item, said));
            runtime.desk_thread_end_call(loaded);
            answered
        };
        let (answer, written) = answered?;
        notify_change(self);
        // The bot is told the words went once they are on disk.
        if let Some(written) = written {
            written
                .wait(DESK_ASK_SAVED_WITHIN)
                .map_err(|_| "desk_thread_unsaved".to_owned())?;
        }
        Ok(answer)
    }

    /// Hide's question for using the screen (mission-156 takeover): the
    /// caller's `hide app` step came back `needs_physical` and the desktop
    /// host holds request `id`; asked as `hide thread ask` asks, so it is
    /// answered from the thread's card, Needs You, the phone or the mini.
    /// `ask.confirm`: the step is one that is hard to undo (`needs_confirm`),
    /// and the card holds what goes with it.
    pub fn desk_thread_screen_ask(
        &self,
        device: &str,
        caller: &str,
        (id, host): (&str, &str),
        ask: &crate::model::ScreenAsk,
    ) -> Result<serde_json::Value, String> {
        if !check_owner_thread(self, "desk.thread_screen_ask") {
            return Err("desk_thread_unavailable".into());
        }
        let (answer, written) = lock_recover(&self.runtime).desk_thread_screen_ask_command(
            device,
            caller,
            (id, host),
            ask,
        )?;
        notify_change(self);
        if let Some(written) = written {
            written
                .wait(DESK_ASK_SAVED_WITHIN)
                .map_err(|_| "desk_ask_unsaved".to_owned())?;
        }
        Ok(answer)
    }

    /// Calls `callback` with each settled screen question once its answer
    /// is on disk (mission-156 takeover): the operator's answer from the
    /// thread's card, Needs You or the phone, or the agent asking something
    /// else first. `hided` hands it to the desktop host holding the request.
    pub fn on_screen_answer<F>(&self, callback: F)
    where
        F: Fn(crate::model::ScreenAnswer) + Send + Sync + 'static,
    {
        if !check_owner_thread(self, "on_screen_answer") {
            return;
        }
        lock_recover(&self.runtime).set_screen_answers(Some(Arc::new(callback)));
    }

    /// Takes down the screen questions still waiting whose requests no
    /// desktop host instance in `live` (`hided`'s marks) holds, once theirs quit or
    /// crashed (mission-156 takeover); how many went.
    pub fn desk_withdraw_screen_asks(&self, live: &[String], before_ms: u64) -> usize {
        if !check_owner_thread(self, "desk.withdraw_screen_asks") {
            return 0;
        }
        let gone = lock_recover(&self.runtime).desk_withdraw_screen_asks(live, before_ms);
        if gone > 0 {
            notify_change(self);
        }
        gone
    }

    /// Takes down screen request `id`'s question while it waits: the
    /// desktop host no longer holds that request (mission-156 takeover).
    pub fn desk_withdraw_screen_ask(&self, id: &str) -> usize {
        if !check_owner_thread(self, "desk.withdraw_screen_ask") {
            return 0;
        }
        let gone = lock_recover(&self.runtime).desk_withdraw_screen_ask(id);
        if gone > 0 {
            notify_change(self);
        }
        gone
    }

    /// Reserve the body until the answer is built, including any unlocked
    /// history read. Each caller ends the call before propagating errors.
    fn desk_thread_begin_call(&self, thread: Option<u64>) -> Option<crate::runtime::DeskBodyRead> {
        let load = lock_recover(&self.runtime).desk_thread_begin_call(thread);
        load.map(Self::desk_thread_read)
    }

    fn desk_thread_read((thread, dir): (u64, std::path::PathBuf)) -> crate::runtime::DeskBodyRead {
        crate::runtime::DeskBodyRead {
            thread,
            body: crate::desk::thread_store::read_body(&dir, thread),
        }
    }

    pub fn mission_command(
        &self,
        device: &str,
        caller: &str,
        expected: &crate::workspace_control::Context,
        command: crate::missions::MissionCommand,
    ) -> Result<serde_json::Value, String> {
        if !check_owner_thread(self, "mission.command") {
            return Err("mission_unavailable".into());
        }
        // A shelved mission's file, and for a reopen its history, is read
        // here, off the lock (`mission_store`).
        let shelved = lock_recover(&self.runtime).shelved_files(&command);
        let visiting = shelved.map(crate::mission_store::ShelfRead::read);
        // The repositories a plan names are read on the mission's machine
        // here, off the lock too (PRD mission-multi-repo D-3), and so is the
        // folder a worker's record is made in.
        let asks = lock_recover(&self.runtime).plan_repository_asks(device, caller, &command);
        let repositories = asks
            .map(crate::runtime::missions::PlanRepositoryAsk::read)
            .unwrap_or_default();
        let ask = lock_recover(&self.runtime).record_work_ask(device, caller, &command);
        let work = ask.map(crate::runtime::mission_work::WorkAsk::read);
        let reads = crate::runtime::missions::CommandReads { repositories, work };
        let (answer, changed) = lock_recover(&self.runtime)
            .mission_command_read(device, caller, expected, command, visiting, reads)?;
        if changed {
            notify_change(self);
        }
        Ok(answer)
    }

    /// Runs `hide agent sleep` (PRD mission-worker-sleep D-20): the end it
    /// starts is the runtime's, so it is asked under the lock.
    pub fn agent_sleep(
        &self,
        device: &str,
        caller: &str,
        expected: &crate::workspace_control::Context,
        id: &str,
        actor: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        if !check_owner_thread(self, "agent.sleep") {
            return Err("agent_unavailable".into());
        }
        let (answer, changed) =
            lock_recover(&self.runtime).agent_sleep_command(device, caller, expected, id, actor)?;
        if changed {
            notify_change(self);
        }
        Ok(answer)
    }

    /// Runs `hide agent switch` (with-hide/hide#3359): the end and the wake it
    /// starts are the runtime's, so it is asked under the lock. `check` asks
    /// how the switch the caller began stands and starts nothing.
    #[allow(clippy::too_many_arguments)]
    pub fn agent_switch(
        &self,
        device: &str,
        caller: &str,
        expected: &crate::workspace_control::Context,
        id: &str,
        actor: Option<&str>,
        profile: &str,
        check: bool,
    ) -> Result<serde_json::Value, String> {
        if !check_owner_thread(self, "agent.switch") {
            return Err("agent_unavailable".into());
        }
        let mut runtime = lock_recover(&self.runtime);
        let (answer, changed) = if check {
            runtime.agent_switch_check(device, caller, expected, id, actor, profile)?
        } else {
            runtime.agent_switch_command(device, caller, expected, id, actor, profile)?
        };
        drop(runtime);
        if changed {
            notify_change(self);
        }
        Ok(answer)
    }

    /// Runs `hide agent archive`: the screen's `세션 보관` for one registered
    /// agent, admitted under the lock like the screen's event.
    pub fn agent_archive(
        &self,
        device: &str,
        caller: &str,
        expected: &crate::workspace_control::Context,
        id: &str,
        actor: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        if !check_owner_thread(self, "agent.archive") {
            return Err("agent_unavailable".into());
        }
        let (answer, changed) = lock_recover(&self.runtime)
            .agent_archive_command(device, caller, expected, id, actor)?;
        if changed {
            notify_change(self);
        }
        Ok(answer)
    }

    /// Starts `hide checkout remove`: the delete dialog's removal of a
    /// worktree on the caller's machine, admitted under the lock, or asks for
    /// the worktrees to be read again before it is judged. The id is the
    /// removal record [`Self::worktree_removal_answer`] reads, and the read
    /// the one [`Self::worktrees_read_landed`] follows; `waited` is that read
    /// once the caller waited for it.
    pub fn worktree_remove(
        &self,
        device: &str,
        caller: &str,
        expected: &crate::workspace_control::Context,
        command: &crate::worktree_command::WorktreeRemove,
        waited: Option<&crate::worktree_command::WorktreesRead>,
    ) -> Result<crate::worktree_command::RemoveTurn, String> {
        if !check_owner_thread(self, "worktree.remove") {
            return Err("worktree_remove_worker_unavailable".into());
        }
        let started = lock_recover(&self.runtime)
            .worktree_remove_command(device, caller, expected, command, waited);
        // A refusal can still have asked for a fresh worktree list.
        notify_change(self);
        started
    }

    /// How the removal `id` ended, `None` while it runs. A record another
    /// removal replaced answers that its result is unknown. The caller waits
    /// for the next announcement in between, so this read answers the last
    /// one as a window's does: with no window open nothing else would, and no
    /// later change would be announced.
    pub fn worktree_removal_answer(&self, id: u64) -> Option<crate::worktree_command::RemovalEnd> {
        use crate::worktree_command::{RemovalEnd, answer, misread};
        let refused = |code: &str| {
            Some(RemovalEnd {
                answer: Err(code.into()),
                misread: false,
            })
        };
        if !check_owner_thread(self, "worktree.removal_answer") {
            return refused("worktree_remove_worker_unavailable");
        }
        self.notifier.clear_announcement();
        let runtime = lock_recover(&self.runtime);
        match runtime.worktree_removal_record(id) {
            Some(removal) => answer(removal).map(|answer| RemovalEnd {
                answer,
                misread: misread(removal),
            }),
            None => refused("worktree_remove_result_unknown"),
        }
    }

    /// Whether the read of worktrees a command waits for has landed, or none
    /// is left to land. It answers the last announcement, as
    /// [`Self::worktree_removal_answer`] does.
    pub fn worktrees_read_landed(&self, read: &crate::worktree_command::WorktreesRead) -> bool {
        if !check_owner_thread(self, "worktree.read_landed") {
            return true;
        }
        self.notifier.clear_announcement();
        lock_recover(&self.runtime).worktrees_read_landed(read)
    }

    /// Runs a `hide task` command (PRD hide-plan D-27): one change under the
    /// lock, saved by the link worker, judged with the evidence `proofs`
    /// already read. A change whose evidence still needs reading answers
    /// the reads, which the caller makes off the owner thread before asking
    /// again with what they read (PRD hide-plan-delegate D-19).
    pub fn plan_command(
        &self,
        device: &str,
        caller: &str,
        expected: &crate::workspace_control::Context,
        command: crate::plans::PlanCommand,
        proofs: &crate::plans::Proofs,
    ) -> Result<crate::plans::PlanTurn, String> {
        if !check_owner_thread(self, "plan.command") {
            return Err("plan_unavailable".into());
        }
        let turn =
            lock_recover(&self.runtime).plan_command(device, caller, expected, command, proofs)?;
        if let crate::plans::PlanTurn::Answered { changed: true, .. } = &turn {
            notify_change(self);
        }
        Ok(turn)
    }

    /// Runs a `hide todo` command: one change under the lock, through what
    /// the board's own events do.
    pub fn todo_command(
        &self,
        device: &str,
        caller: &str,
        context: &crate::workspace_control::Context,
        request_id: String,
        command: crate::todos::TodoCommand,
    ) -> Result<serde_json::Value, String> {
        if !check_owner_thread(self, "todo.command") {
            return Err("todo_unavailable".into());
        }
        let (answer, changed) = lock_recover(&self.runtime)
            .todo_command(device, caller, context, request_id, command)?;
        if changed {
            notify_change(self);
        }
        Ok(answer)
    }

    /// The plan and mission summary the prompt hook keeps for `caller`'s
    /// pane (PRD hide-plan D-30); none for a caller in no pane.
    pub fn plan_context(
        &self,
        device: &str,
        caller: &str,
    ) -> Option<hide_agent_hooks::plan_record::PlanContext> {
        if !check_owner_thread(self, "plan.context") {
            return None;
        }
        lock_recover(&self.runtime).plan_context(device, caller)
    }

    /// What the agent hook in `caller`'s pane on `device` reported
    /// (`HookCommand::Status`), with the processes from its sender up to the
    /// pane's shell when that machine's kernel could name them. A short
    /// admission that records it in memory; the coordinator it wakes
    /// publishes what changed. A report that names a new session answers the
    /// wait for the engine's write of it, which the caller waits on off this
    /// thread before it answers the hook, so an agent goes on only once its
    /// session is on disk for the next daemon (#3505).
    pub fn hook_status(
        &self,
        device: &str,
        caller: &str,
        report: &hide_node_link::panes::HookStatusReport,
        lineage: Option<&[hide_agent_hooks::hook_request::ExecProcess]>,
    ) -> Result<Option<crate::engine::SavedWait>, &'static str> {
        if !check_owner_thread(self, "hook.status") {
            return Err("hook_status_unavailable");
        }
        let target = {
            let mut runtime = lock_recover(&self.runtime);
            runtime.ingest_hook_status(device, caller, report)?;
            runtime.hook_session_target(device, caller, report)
        };
        // The engine is asked off the runtime lock, as every engine call is.
        if let (Some((engine, pane)), Some(session)) = (target, report.session.as_deref()) {
            match engine.hook_session(&pane, &report.runtime, session, lineage) {
                // One the engine did not heal was never cut (PRD
                // letters-missions-simplify D-19, B17).
                Ok(healed) => {
                    if report.turn == Some(hide_node_link::panes::HookTurn::Working) {
                        engine.turn_taken(&pane);
                    }
                    // A resume the engine said is taken and settled first,
                    // in the same step, so this report never meets one
                    // taken and not settled.
                    let mut runtime = lock_recover(&self.runtime);
                    runtime.take_heal(device, engine.as_ref(), crate::links::now_ms());
                    runtime.hook_after_heal(device, caller, healed);
                    drop(runtime);
                    return Ok(engine.saved_wait(&pane));
                }
                Err(error) => crate::diagnostic!(serde_json::json!({
                    "component": "agent_hooks", "kind": "hook_session.refused",
                    "pane": caller, "device": device, "agent": report.runtime,
                    "message": error.to_string(),
                })),
            }
        }
        Ok(None)
    }

    /// What `hide agent exec` in `caller`'s pane on `device` reported of
    /// the profile's start the engine typed there
    /// (`HookCommand::AgentExec`, PRD agent-profiles B22): handed to the
    /// pane's engine, which keeps it with that start's attempt. The engine
    /// is told off the runtime lock, as every engine call is; a refusal is
    /// what a `Ready` reads as "do not start".
    pub fn agent_exec(
        &self,
        device: &str,
        caller: &str,
        report: crate::engine::AgentExecReport,
    ) -> Result<(), &'static str> {
        if !check_owner_thread(self, "agent.exec") {
            return Err("agent_exec_unavailable");
        }
        let (machine, pane) = crate::address::split_pane(device, caller);
        let engine = lock_recover(&self.runtime)
            .delivery_engine(machine)
            .ok_or("agent_exec_engine_unavailable")?;
        engine.agent_exec(pane, report).map_err(|error| {
            crate::diagnostic!(serde_json::json!({
                "component": "launch", "kind": "agent_exec.refused",
                "pane": caller, "device": device, "message": error.to_string(),
            }));
            "agent_exec_refused"
        })
    }

    /// What `hide agent exec` in a pane asks before it checks its program
    /// (`AgentExecEvent::Profile`), planned on the owner thread: the
    /// attempt's checked profile, read from the pane's engine, and the link
    /// to that pane's machine, which the caller asks off this thread
    /// ([`ExecAsk::ask`]). Refused, as a report is, unless that attempt runs
    /// in the pane with no `Ready` yet.
    pub fn prepare_exec_start(
        &self,
        device: &str,
        caller: &str,
        attempt: &str,
    ) -> Result<ExecAsk, &'static str> {
        if !check_owner_thread(self, "agent.exec_start") {
            return Err("agent_exec_unavailable");
        }
        let (machine, pane) = crate::address::split_pane(device, caller);
        let runtime = lock_recover(&self.runtime);
        let engine = runtime
            .delivery_engine(machine)
            .ok_or("agent_exec_engine_unavailable")?;
        let node = runtime.linked_node(machine).ok().map(|(_, link)| link);
        drop(runtime);
        let checked = engine.exec_attempt(pane, attempt).map_err(|error| {
            crate::diagnostic!(serde_json::json!({
                "component": "launch", "kind": "exec_start.not_taken",
                "pane": caller, "device": device, "message": error.to_string(),
            }));
            match error {
                crate::engine::EngineError::Refused { code, .. }
                    if code == crate::engine::ATTEMPT_UNKNOWN =>
                {
                    crate::engine::ATTEMPT_UNKNOWN
                }
                _ => "agent_exec_refused",
            }
        })?;
        Ok(ExecAsk { node, checked })
    }

    /// `hide agent catalog`: the agents, models and efforts of `machine`, or
    /// of the caller's own `device` (PRD software-factory-conductor D-35);
    /// a paired machine's is its own core's, which the caller asks off this
    /// thread ([`crate::core_calls::CatalogAsk::run`], with-hide/hide#3747).
    pub fn agent_catalog(
        &self,
        device: &str,
        machine: Option<&str>,
        timed_out: bool,
    ) -> Result<crate::core_calls::Catalog, String> {
        if !check_owner_thread(self, "agent.catalog") {
            return Err("catalog_unavailable".into());
        }
        lock_recover(&self.runtime).agent_catalog_plan(device, machine, timed_out)
    }

    /// This machine's own agent catalog, for the paired machine `key` that
    /// opens it and asked for it (with-hide/hide#3747).
    pub fn core_catalog(&self, key: &str, timed_out: bool) -> Result<serde_json::Value, String> {
        if !check_owner_thread(self, "agent.core_catalog") {
            return Err("catalog_unavailable".into());
        }
        lock_recover(&self.runtime).core_catalog(key, timed_out)
    }

    /// What a path is among this machine's own projects, for the paired
    /// machine `key` that asked its core (with-hide/hide#3755). A refusal
    /// is a delivery refusal string (`coordination::split_refusal`).
    pub fn core_project(
        &self,
        key: &str,
        command: &serde_json::Value,
    ) -> Result<crate::core_calls::ProjectReply, String> {
        if !check_owner_thread(self, "agent.core_project") {
            return Err("delivery_unavailable".into());
        }
        crate::runtime::Runtime::core_project(&self.runtime, key, command)
    }

    /// `hide agent profile` for a caller on `device`: the change planned
    /// under the lock, which the daemon then runs off this thread
    /// (`agent_profiles::Prepared::run`). A refusal is a delivery refusal
    /// string (`coordination::split_refusal`).
    pub fn prepare_agent_profile(
        &self,
        device: &str,
        command: crate::agent_profiles::ProfileCommand,
    ) -> Result<crate::agent_profiles::Prepared, String> {
        if !check_owner_thread(self, "agent_profile.prepare") {
            return Err(crate::agent_profiles::UNANSWERED.into());
        }
        lock_recover(&self.runtime).prepare_agent_profile_command(device, command)
    }

    /// `hide skill` / `hide mcp` for a caller in `pane_id` on `device`: a
    /// read answered at once, or a change queued, which the daemon then
    /// waits on off this thread (`store_command::Prepared::run`). A refusal
    /// is a delivery refusal string (`coordination::split_refusal`).
    pub fn prepare_store(
        &self,
        device: &str,
        pane_id: &str,
        command: crate::store_command::StoreCommand,
    ) -> Result<crate::store_command::Prepared, String> {
        if !check_owner_thread(self, "store.prepare") {
            return Err(crate::store_command::UNAVAILABLE.into());
        }
        let mut runtime = lock_recover(&self.runtime);
        let prepared = runtime.prepare_store_command(device, pane_id, command);
        drop(runtime);
        self.notifier.notify();
        prepared
    }

    /// A read of the operator's agent definition folder in `home`, made off
    /// the lock by the daemon at its start and at each later ask (PRD
    /// engine-bundle-3-core-owns D-17); the first one turns the definitions
    /// on for this core. A change announces like a dispatch.
    pub fn set_agent_definitions(
        &self,
        home: std::path::PathBuf,
        read: Result<hide_agent_adapter::definition::Catalog, String>,
    ) {
        if !check_owner_thread(self, "agent.definitions") {
            return;
        }
        if crate::runtime::settle_and_hand_off(&self.runtime, home, read) {
            notify_change(self);
        }
    }

    /// `hide device` for a caller on `device`: a registration or removal
    /// changes the snapshot the shell draws, so it announces like a dispatch.
    pub fn device_command(
        &self,
        device: &str,
        command: crate::device_command::DeviceCommand,
    ) -> Result<crate::core_calls::DeviceAnswer, String> {
        use crate::core_calls::DeviceAnswer;
        if !check_owner_thread(self, "device.command") {
            return Err("device_unavailable".into());
        }
        if let crate::device_command::DeviceCommand::Leftover { device_id, remove } = &command {
            return lock_recover(&self.runtime)
                .device_leftover_ask(device, device_id.as_deref(), *remove)
                .map(DeviceAnswer::Asked);
        }
        let (answer, retired_syncs) = {
            let mut runtime = lock_recover(&self.runtime);
            let answer = runtime.device_command(device, command);
            (answer, runtime.take_retired_remote_syncs())
        };
        drop(retired_syncs);
        let (value, changed) = answer?;
        if changed {
            notify_change(self);
        }
        Ok(DeviceAnswer::Answer(value))
    }

    /// `hide <path>` for a caller on `device`: brings the project holding
    /// `path` in front, or starts its registration, under `request_id`,
    /// whose receipt [`Self::project_open_receipt`] reads; `unheld` says
    /// whether a folder no registered checkout holds may be registered, and
    /// `caller` is the pane the command ran in, when it ran in one (an
    /// agent's adds a temporary project).
    pub fn project_open(
        &self,
        device: &str,
        path: &str,
        request_id: &str,
        unheld: crate::project_open::Unheld,
        caller: Option<&str>,
    ) -> Result<(), String> {
        if !check_owner_thread(self, "project.open") {
            return Err("project_open_unavailable".into());
        }
        let (changed, retired_syncs) = {
            let mut runtime = lock_recover(&self.runtime);
            let changed = runtime.project_open(device, path, request_id, unheld, caller);
            (changed, runtime.take_retired_remote_syncs())
        };
        drop(retired_syncs);
        if changed? {
            notify_change(self);
        }
        Ok(())
    }

    /// Where the `hide <path>` request `request_id` stands.
    pub fn project_open_receipt(
        &self,
        request_id: &str,
    ) -> Option<crate::project_open::ProjectOpenReceipt> {
        lock_recover(&self.runtime).project_open_receipt(request_id)
    }

    /// `hide ps` for a caller on `device` in `pane`: the rows are taken under
    /// the lock, and joined with the ledger and serialized after it.
    pub fn ps(&self, device: &str, pane: &str, all: bool) -> Result<serde_json::Value, String> {
        if !check_owner_thread(self, "agent.ps") {
            return Err("ps_unavailable".into());
        }
        let rows = lock_recover(&self.runtime).ps_rows(device, pane)?;
        serde_json::to_value(rows.answer(all)).map_err(|_| "ps_unavailable".into())
    }

    /// Checks a `hide pane`, `hide agent read` or `hide checkout purpose`
    /// caller and resolves what its command acts on; the command's engine
    /// calls then run on the daemon's blocking task, off this lock.
    pub fn prepare_pane_command(
        &self,
        device: &str,
        caller: &str,
        expected: &crate::workspace_control::Context,
        command: crate::pane_command::PaneCommand,
    ) -> Result<crate::pane_command::Prepared, String> {
        if !check_owner_thread(self, "pane.prepare") {
            return Err("pane_unavailable".into());
        }
        let mut prepared =
            lock_recover(&self.runtime).prepare_pane_command(device, caller, expected, command)?;
        prepared.runtime = std::sync::Arc::downgrade(&self.runtime);
        Ok(prepared)
    }

    /// Checks a `hide memory` caller and takes what its command needs; the
    /// command then runs on the daemon's blocking task, off this lock.
    pub fn prepare_memory(
        &self,
        device: &str,
        caller: &str,
        expected: &crate::workspace_control::Context,
        command: crate::memory_command::MemoryCommand,
    ) -> Result<crate::memory_command::PreparedMemory, String> {
        if !check_owner_thread(self, "memory.prepare") {
            return Err("memory_unavailable".into());
        }
        lock_recover(&self.runtime).prepare_memory(device, caller, expected, command)
    }

    /// The operator acted from a phone, somewhere the core does not see,
    /// over `road`: its first action of a UTC day counts once.
    pub fn note_phone_active(&self, road: crate::product_analytics::PhoneRoad) {
        if !check_owner_thread(self, "product_analytics.active") {
            return;
        }
        lock_recover(&self.runtime).note_phone_active(road);
    }

    /// The operator used a main feature somewhere the core does not see (a
    /// phone's answer, or a pairing the daemon finished): its first use of a
    /// UTC day counts once.
    pub fn note_feature_used(&self, feature: crate::product_analytics::Feature) {
        if !check_owner_thread(self, "product_analytics.feature") {
            return;
        }
        lock_recover(&self.runtime).note_feature_used(feature);
    }

    pub fn prepare_delivery_human(&self) -> Result<crate::delivery::worker::PreparedHuman, String> {
        if !check_owner_thread(self, "delivery.human.prepare") {
            return Err("delivery_unavailable".into());
        }
        lock_recover(&self.runtime).prepare_delivery_human()
    }

    /// What moves this machine's Herdr save into the core's own engine
    /// (PRD engine-bundle-4-herdr-removal D-6 to D-8); `hided` installs one
    /// only on a core that runs its own engine. Looks at the save at once.
    pub fn set_herdr_import(&self, machine: Arc<dyn crate::herdr_import::Machine>) {
        if check_owner_thread(self, "set_herdr_import") {
            let mut runtime = lock_recover(&self.runtime);
            runtime.install_herdr_import(
                machine,
                Arc::downgrade(&self.runtime),
                self.notifier.clone(),
            );
        }
    }

    /// What the screen offers for this machine's Herdr save now
    /// (`status.herdr_import`), for `hide import herdr` (PRD
    /// engine-bundle-4-herdr-removal B17).
    pub fn herdr_import_shown(&self) -> Option<crate::model::HerdrImportSnapshot> {
        lock_recover(&self.runtime)
            .snapshot()
            .status
            .herdr_import
            .clone()
    }

    /// What gives the Desk process its identity and places (PRD Desk 1차);
    /// starts Desk's worker, which looks at the agents at once.
    pub fn set_desk(&self, platform: Arc<dyn crate::desk::DeskPlatform>) {
        if check_owner_thread(self, "set_desk") {
            let mut runtime = lock_recover(&self.runtime);
            runtime.install_desk(
                platform,
                Arc::downgrade(&self.runtime),
                self.notifier.clone(),
            );
            drop(runtime);
            notify_change(self);
        }
    }

    /// The checkout roots the daemon verified, by the identity each was
    /// opened with, which the core's own file work is checked against.
    pub fn set_file_roots(&self, roots: crate::files::FileRoots) {
        if check_owner_thread(self, "set_file_roots")
            && lock_recover(&self.runtime).set_file_roots(roots)
        {
            notify_change(self);
        }
    }

    /// The link to the node `device_id` names, for the daemon's own
    /// requests that answer outside the snapshot (the Explorer's listing and
    /// watch, the links query). Asking may start a device's helper, which
    /// the snapshot announces.
    pub fn node_link(
        &self,
        device_id: &str,
    ) -> Result<std::sync::Arc<dyn crate::node_access::NodeLink>, String> {
        if !check_owner_thread(self, "node_link") {
            return Err("the core was called off its owner thread".to_owned());
        }
        let result = lock_recover(&self.runtime).node_link(device_id);
        // Only a refusal can have started a helper connection.
        if result.is_err() {
            notify_change(self);
        }
        result
    }

    /// The paths of the projects registered on `device_id`, which a node's
    /// answer of the projects worth adding leaves out (PRD
    /// device-add-project D-11).
    pub fn registered_paths(&self, device_id: &str) -> Vec<String> {
        if !check_owner_thread(self, "registered_paths") {
            return Vec::new();
        }
        lock_recover(&self.runtime).registered_paths(device_id)
    }

    /// Holds the files of a send the core refused after hided committed
    /// them, so the box sends them again by path as a taken-back post's
    /// (review O5).
    pub fn desk_hold_files(&self, files: Vec<crate::model::DeskAttachment>) {
        if !check_owner_thread(self, "desk_hold_files") {
            return;
        }
        lock_recover(&self.runtime).desk_hold_files(files);
    }

    /// Whether a Desk seat's process still holds `grant` on this machine
    /// (`device`), which hided asks before it takes a command of
    /// `hide:desk:<grant>`'s credential; the core asks it again where it
    /// acts as that caller (D-06).
    pub fn desk_grant_live(&self, device: &str, grant: u64) -> bool {
        if !check_owner_thread(self, "desk_grant_live") {
            return false;
        }
        lock_recover(&self.runtime)
            .desk_authority(device, grant)
            .is_ok()
    }

    /// The checkout the hooks of the Hide Bot seat holding `grant` are
    /// answered for (ADR 0068), none when its bot has no default project
    /// on this machine or no seat holds the grant.
    pub fn desk_seat_context(&self, grant: u64) -> Option<crate::workspace_control::Context> {
        if !check_owner_thread(self, "desk_seat_context") {
            return None;
        }
        lock_recover(&self.runtime).desk_seat_context(grant)
    }

    /// The bot's own Memory the hooks of the Hide Bot seat holding `grant`
    /// give beside its project's (ADR 0068), none while it is off.
    pub fn desk_seat_memory(&self, grant: u64) -> Option<crate::memory_hook::Scope> {
        if !check_owner_thread(self, "desk_seat_memory") {
            return None;
        }
        lock_recover(&self.runtime).desk_seat_memory(grant)
    }

    /// The paths of the files Desk's waiting messages and its turn under way
    /// still name, which Desk's folder keeps whatever its cap says.
    pub fn desk_files_in_use(&self) -> Vec<String> {
        if !check_owner_thread(self, "desk_files_in_use") {
            return Vec::new();
        }
        lock_recover(&self.runtime).desk_files_in_use()
    }

    /// The paths of the files the operator's waiting words name (PRD
    /// desk-queue D-12), which hided's folder for waiting input keeps
    /// whatever its cap says.
    pub fn input_files_in_use(&self) -> Vec<String> {
        if !check_owner_thread(self, "input_files_in_use") {
            return Vec::new();
        }
        lock_recover(&self.runtime).input_queue_files_in_use()
    }

    /// `pane_id`'s waiting words as every screen draws them, for a phone's
    /// open detail; none while it holds none.
    pub fn input_queue(&self, pane_id: &str) -> Option<serde_json::Value> {
        if !check_owner_thread(self, "input_queue") {
            return None;
        }
        lock_recover(&self.runtime)
            .input_queue_snapshot(pane_id)
            .and_then(|snapshot| serde_json::to_value(snapshot).ok())
    }

    /// The words `pane_id`'s terminal input holds, as the strip above a
    /// phone's reply shows them (`runtime/leftover.rs`); none while it holds
    /// none or was not read.
    pub fn leftover(&self, pane_id: &str) -> Option<serde_json::Value> {
        if !check_owner_thread(self, "leftover") {
            return None;
        }
        lock_recover(&self.runtime)
            .leftover_snapshot(pane_id)
            .and_then(|snapshot| serde_json::to_value(snapshot).ok())
    }

    /// The agent kind whose terminal input a write to `pane_id` reads before
    /// it types (`operator_input::Typed::Words`): one whose composer Hide
    /// trusts there, as letters do; empty where it reads none.
    pub fn composer_kind(&self, pane_id: &str) -> String {
        if !check_owner_thread(self, "composer_kind") {
            return String::new();
        }
        lock_recover(&self.runtime).composer_kind(pane_id)
    }

    /// Whether the operator's words to `pane_id` wait in its line now rather
    /// than being typed (PRD desk-queue D-01): its agent works, or words wait
    /// ahead of them. A phone's reply asks before it types.
    pub fn input_waits(&self, pane_id: &str) -> bool {
        if !check_owner_thread(self, "input_waits") {
            return false;
        }
        lock_recover(&self.runtime).input_route(pane_id) == crate::input_queue::Route::Queue
    }

    /// Holds the operator's words at the end of `pane_id`'s line, with the
    /// files at `paths` (kept in hided's folder for waiting input, `bytes`
    /// together) that a device's pane stages under `stage_id` when they go.
    /// Refused past the line's caps (`queue_full`, `queue_files_full`).
    pub fn queue_input(
        &self,
        pane_id: &str,
        text: String,
        paths: Vec<String>,
        bytes: u64,
        stage_id: String,
    ) -> Result<u64, String> {
        if !check_owner_thread(self, "queue_input") {
            return Err("core_unavailable".to_owned());
        }
        let queued = lock_recover(&self.runtime)
            .queue_input(pane_id, text, paths, bytes, stage_id)
            .map_err(str::to_owned);
        if queued.is_ok() {
            self.notifier.notify();
        }
        queued
    }

    /// A step of ■ in `pane_id` (PRD desk-queue D-08, D-24), whose keys the
    /// caller types off the lock: `Start` answers the keys, refused while the
    /// agent asks or rests, and holds its waiting words; `Ready` looks once
    /// more, right before the keys go; `Answered` pauses the words when the
    /// keys may have landed.
    pub fn interrupt(
        &self,
        pane_id: &str,
        step: crate::InterruptStep,
    ) -> Result<Vec<String>, String> {
        if !check_owner_thread(self, "interrupt") {
            return Err("core_unavailable".to_owned());
        }
        let keys = lock_recover(&self.runtime)
            .interrupt_step(pane_id, step)
            .map_err(str::to_owned);
        self.notifier.notify();
        keys
    }

    /// Why a link from `node` would be refused now, if it would.
    pub fn inbound_refusal(&self, node: &str) -> Option<String> {
        if !check_owner_thread(self, "inbound_refusal") {
            return Some("core_unavailable".to_owned());
        }
        lock_recover(&self.runtime)
            .inbound_refusal(node)
            .map(str::to_owned)
    }

    /// What `device`'s switch to its machine's own connection starts from
    /// (PRD device-connect-iroh D-45, D-49), or the code of why it cannot
    /// be switched.
    pub fn device_switch_source(
        &self,
        device: &str,
    ) -> Result<crate::DeviceSwitchSource, &'static str> {
        if !check_owner_thread(self, "device_switch_source") {
            return Err("hide_unavailable");
        }
        lock_recover(&self.runtime).device_switch_source(device)
    }

    /// Whether the helper device `device` took the connection of the
    /// machine under `key`: `None` while its switch is under way.
    pub fn device_switch_landed(&self, device: &str, key: &str) -> Option<bool> {
        if !check_owner_thread(self, "device_switch_landed") {
            return Some(false);
        }
        lock_recover(&self.runtime).device_switch_landed(device, key)
    }

    /// How many terminals of this machine's the helper device `device`
    /// lists, read on the connection it has: what a switch that goes on
    /// with a folder of this machine's own asks first, since that folder
    /// takes up none of them. None while its session is unread, which is
    /// not known to list none.
    pub fn device_terminals(&self, device: &str) -> Option<usize> {
        if !check_owner_thread(self, "device_terminals") {
            return None;
        }
        lock_recover(&self.runtime).device_terminals(device)
    }

    /// Takes the link a node that dialed this core brought (PRD
    /// core-host-node-remote-core D-04, D-10), registering the node on its
    /// first link; the refusal is the reason the node is told.
    pub fn accept_inbound_node(
        &self,
        node: &str,
        label: &str,
        arrived: crate::remote::Arrived,
    ) -> Result<(), String> {
        if !check_owner_thread(self, "accept_inbound_node") {
            return Err("core_unavailable".to_owned());
        }
        let (accepted, retired_syncs) = {
            let mut runtime = lock_recover(&self.runtime);
            let accepted = runtime.accept_inbound_node(node, label, arrived);
            (accepted, runtime.take_retired_remote_syncs())
        };
        drop(retired_syncs);
        if accepted.is_ok() {
            notify_change(self);
        }
        accepted
    }

    /// Who answers a call proved only by the folder it was made in on this
    /// machine (`Runtime::folder_call`, PRD device-connect-iroh D-55).
    pub fn folder_call(&self, folder: &str) -> crate::guest_panes::FolderCall {
        if !check_owner_thread(self, "folder_call") {
            return crate::guest_panes::FolderCall::Host;
        }
        lock_recover(&self.runtime).folder_call(folder)
    }

    /// The engine the core holds for a connected device; `None` when the
    /// device is not connected. The daemon reads and writes a device pane
    /// through it without joining the attach set, and asks it off the
    /// runtime lock: only taking the handle is under the lock.
    pub fn device_engine(&self, device_id: &str) -> Option<crate::engine::EngineHandle> {
        if !check_owner_thread(self, "device_engine") {
            return None;
        }
        lock_recover(&self.runtime)
            .device_engine(device_id)
            .map(crate::engine::EngineHandle::new)
    }

    /// Where the files a phone's reply attaches go before its words are
    /// typed into a pane of `device_id`: the same step the desktop
    /// conversation's input takes. Only taking it is under the lock;
    /// `Attach::words` calls the nodes off it.
    pub fn input_attach(&self, device_id: &str) -> Option<crate::operator_input::Attach> {
        if !check_owner_thread(self, "input_attach") {
            return None;
        }
        Some(lock_recover(&self.runtime).input_attach(device_id))
    }

    /// The gate a writer that bypasses a node's terminal (a phone's reply)
    /// asks at the write: it refuses a pane whose agent is ending, asleep or
    /// waking. Taken once and kept; the runtime keeps it current.
    pub fn input_gate(&self) -> std::sync::Arc<crate::input_gate::PaneInputGate> {
        lock_recover(&self.runtime).input_gate()
    }

    /// Daemon-only read of consented, connected SSH routes. Opening a route
    /// happens after this call has released the runtime lock.
    pub fn workspace_remote_routes(&self) -> Vec<crate::WorkspaceRemoteRoute> {
        if !check_owner_thread(self, "workspace_remote_routes") {
            return Vec::new();
        }
        lock_recover(&self.runtime).workspace_remote_routes()
    }

    pub fn browser_route_source(
        &self,
        device_id: &str,
        checkout_path: &str,
        view_id: &str,
        load: u64,
    ) -> Option<crate::workspace_control::BrowserRouteSource> {
        if !check_owner_thread(self, "browser_route_source") {
            return None;
        }
        lock_recover(&self.runtime).browser_route_source(device_id, checkout_path, view_id, load)
    }

    /// The grants of the outside files whose View is open now, each with
    /// whether an agent opened it (`Runtime::outside_grants`). One short read
    /// under the lock.
    pub fn outside_grants(&self) -> std::collections::HashMap<String, bool> {
        if !check_owner_thread(self, "outside_grants") {
            return std::collections::HashMap::new();
        }
        lock_recover(&self.runtime).outside_grants()
    }

    /// Daemon-only pane query. The daemon validates the process that asked;
    /// the core then resolves current pane membership at the point of use.
    /// Only owned result data leaves the runtime lock.
    /// The registered Projects and the caller checkout's own, for a
    /// `hide links` read the daemon then answers off this thread.
    pub fn links_scope(
        &self,
        context: &crate::workspace_control::Context,
    ) -> Option<crate::links::query::Scope> {
        if !check_owner_thread(self, "links_scope") {
            return None;
        }
        lock_recover(&self.runtime).links_scope(context)
    }

    /// What a `hide session` command reads, which the daemon then answers
    /// off this thread (`links::session_command::run`).
    pub fn session_scope(
        &self,
        context: &crate::workspace_control::Context,
    ) -> Option<crate::links::session_command::SessionScope> {
        if !check_owner_thread(self, "session_scope") {
            return None;
        }
        lock_recover(&self.runtime).session_scope(context)
    }

    /// What a session start in `pane` reads the Project's other sessions
    /// from, which the daemon then reads off this thread
    /// (`links::session_brief`); none for a delegated session.
    pub fn brief_scope(
        &self,
        context: &crate::workspace_control::Context,
        pane: &str,
        own_session_id: &str,
    ) -> Option<crate::links::session_brief::BriefScope> {
        if !check_owner_thread(self, "brief_scope") {
            return None;
        }
        lock_recover(&self.runtime).brief_scope(context, pane, own_session_id)
    }

    /// The native session the registered agent `id` runs.
    pub fn agent_session(&self, id: &str) -> Option<crate::links::ledger::SessionIdentity> {
        if !check_owner_thread(self, "agent_session") {
            return None;
        }
        lock_recover(&self.runtime).registered_agent_session(id)
    }

    /// Each session's agent id, live state and archive time, in the order
    /// asked.
    pub fn session_facts(
        &self,
        sessions: &[crate::links::ledger::SessionIdentity],
    ) -> Vec<crate::links::session_command::SessionFacts> {
        if !check_owner_thread(self, "session_facts") {
            return Vec::new();
        }
        lock_recover(&self.runtime).session_facts(sessions)
    }

    /// `hide session rename`: names `session`, or clears its name when
    /// `name` is empty (`session_names`). `stored_manual` is the agent's
    /// manual title as the ledger holds it, read off this thread: a complete
    /// read's, and none is not known (`session_names::of_column`).
    pub fn rename_session(
        &self,
        session: &crate::links::ledger::SessionIdentity,
        name: &str,
        stored_manual: Option<String>,
    ) -> Result<Option<crate::session_names::HideName>, &'static str> {
        if !check_owner_thread(self, "rename_session") {
            return Err("core_unavailable");
        }
        let stored = crate::session_names::Settled::of(crate::session_names::of_column(
            stored_manual.as_deref(),
        ));
        let renamed = lock_recover(&self.runtime).rename_session(session, name, Some(stored));
        if renamed.is_ok() {
            self.notifier.notify();
        }
        renamed
    }

    /// A record read off the screen's slot, with its `PR` sections laid as
    /// the screen lays them.
    pub fn session_record_pulls(
        &self,
        record: crate::links::ledger::SessionRecord,
    ) -> crate::links::ledger::SessionRecord {
        if !check_owner_thread(self, "session_record_pulls") {
            return record;
        }
        lock_recover(&self.runtime).laid_record_pulls(record)
    }

    /// What a hook's Memory read for `pane`, a pane in `context` as the hook
    /// names it, is answered from, which the daemon then answers off this
    /// thread (`crate::memory_hook::answer_joined`), or why there is none.
    pub fn memory_scope(
        &self,
        context: &crate::workspace_control::Context,
        pane: &str,
    ) -> Result<crate::memory_hook::Scope, &'static str> {
        if !check_owner_thread(self, "memory_scope") {
            return Err("core_unavailable");
        }
        lock_recover(&self.runtime).memory_scope(context, pane)
    }

    /// What a prompt hook in `caller`'s pane on `device` reads the open
    /// questions of `session_id`, its session, from; none when it gives none
    /// (`links::agent_asks`, docs/status-model.md, A question still waiting).
    pub fn asks_give_scope(
        &self,
        device: &str,
        caller: &str,
        session_id: &str,
    ) -> Option<crate::links::agent_asks::GiveScope> {
        if !check_owner_thread(self, "asks.give") {
            return None;
        }
        lock_recover(&self.runtime).asks_give_scope(device, caller, session_id)
    }

    /// What `hide session fold-ask` of question `id` from `caller`'s pane or
    /// Hide Bot seat writes through, run off the owner thread by the caller (`FoldScope::run`).
    pub fn fold_ask_scope(
        &self,
        device: &str,
        caller: &str,
        expected: &crate::workspace_control::Context,
        id: &str,
    ) -> Result<crate::links::agent_asks::FoldScope, String> {
        if !check_owner_thread(self, "asks.fold") {
            return Err("ask_unavailable".into());
        }
        lock_recover(&self.runtime).fold_ask_scope(device, caller, expected, id)
    }

    pub fn workspace_control_query(
        &self,
        device_id: &str,
        pane_id: &str,
        query: crate::workspace_control::Query,
    ) -> Result<crate::workspace_control::QueryResult, crate::workspace_control::Refusal> {
        if !check_owner_thread(self, "workspace_control_query") {
            return Err(crate::workspace_control::Refusal {
                reason: "core_unavailable",
                next_action: "Reconnect Hide and retry",
            });
        }
        lock_recover(&self.runtime).workspace_control_query(device_id, pane_id, query)
    }

    /// A pane-scoped View action runs as one core transition. The daemon
    /// attests the caller, and the core rechecks current membership.
    pub fn workspace_control_prepare_action(
        &self,
        device_id: &str,
        pane_id: &str,
        expected: &crate::workspace_control::Context,
        request_id: &str,
        action: &crate::workspace_control::Action,
    ) -> Result<crate::workspace_control::ActionPreparation, crate::workspace_control::Refusal>
    {
        if !check_owner_thread(self, "workspace_control_prepare_action") {
            return Err(crate::workspace_control::Refusal {
                reason: "core_unavailable",
                next_action: "Reconnect Hide and retry",
            });
        }
        lock_recover(&self.runtime)
            .workspace_control_prepare_action(device_id, pane_id, expected, request_id, action)
    }

    pub fn workspace_control_action(
        &self,
        device_id: &str,
        pane_id: &str,
        expected: &crate::workspace_control::Context,
        request_id: &str,
        action: crate::workspace_control::Action,
        material: Result<
            Option<crate::workspace_control::ActionMaterial>,
            crate::workspace_control::Refusal,
        >,
    ) -> Result<crate::workspace_control::ActionResult, crate::workspace_control::Refusal> {
        if !check_owner_thread(self, "workspace_control_action") {
            return Err(crate::workspace_control::Refusal {
                reason: "core_unavailable",
                next_action: "Reconnect Hide and retry",
            });
        }
        let result = lock_recover(&self.runtime)
            .workspace_control_action(device_id, pane_id, expected, request_id, action, material);
        if result.as_ref().is_ok_and(|result| result.changed) {
            notify_change(self);
        }
        result
    }

    /// The Views the agent in `pane_id` opened that are open now, whether
    /// the operator has looked at each: the phone's 볼 것 tab (PRD
    /// mobile-companion-ui D-07). `None` when the phone may read none of
    /// them, an error when the core cannot say yet (`Runtime::phone_looks`).
    /// One short read of the View lists under the lock.
    pub fn agent_looks(&self, pane_id: &str) -> Result<Option<crate::model::LookViews>, String> {
        if !check_owner_thread(self, "agent_looks") {
            return Err("not the owner thread".to_owned());
        }
        lock_recover(&self.runtime).phone_looks(pane_id)
    }

    /// The Views of what Hide Bot thread `thread`'s sessions made that are
    /// open now, for the phone's 볼 것 list of the thread (mission-135,
    /// `Runtime::thread_looks`); `None` for a thread Hide Bot does not hold.
    pub fn thread_looks(&self, thread: u64) -> Result<Option<crate::model::LookViews>, String> {
        if !check_owner_thread(self, "thread_looks") {
            return Err("not the owner thread".to_owned());
        }
        Ok(lock_recover(&self.runtime).thread_looks(thread))
    }

    /// What hided's page stills worker has to do (mission-136,
    /// `Runtime::take_still_work`): the pictures wanted of node pages since
    /// its last look, and the names the node links keep when they moved
    /// since `seen`, or always when `seen` is none (a sweep that did not
    /// finish). One short read under the lock.
    pub fn page_still_work(&self, seen: Option<u64>) -> crate::StillWork {
        if !check_owner_thread(self, "page_still_work") {
            return crate::StillWork::default();
        }
        lock_recover(&self.runtime).take_still_work(seen)
    }

    /// The picture `name`, taken at `at_unix_ms`, of the page `ask` asked
    /// for, which its link keeps in place of its earlier one
    /// (`Runtime::keep_page_still`); refused when the link is gone.
    pub fn keep_page_still(
        &self,
        ask: &crate::StillAsk,
        name: &str,
        at_unix_ms: u64,
    ) -> Result<(), String> {
        if !check_owner_thread(self, "keep_page_still") {
            return Err("not the owner thread".to_owned());
        }
        let kept = lock_recover(&self.runtime).keep_page_still(ask, name, at_unix_ms);
        if kept.is_ok() {
            notify_change(self);
        }
        kept.map_err(str::to_owned)
    }

    /// Where each session a page of a thread names runs now, as the
    /// desktop's thread page places them (`ThreadPage::sessions`): a
    /// letter's addressee, a spawn's new agent and a letter's sender, for
    /// the phone's conversation; first each reply whose answer the record
    /// does not hold is addressed by the letter it sent from `session`, the
    /// conversation's native session, the same lookup the desktop's page
    /// reader makes (`address_replies`). The ledger is read outside the lock;
    /// local bot names use Desk's indexes under a separate short lock.
    pub fn thread_sessions(
        &self,
        session: &str,
        updates: &[serde_json::Value],
        parts: &mut std::collections::BTreeMap<String, hide_session::thread::HideCall>,
    ) -> std::collections::BTreeMap<String, crate::model::ThreadSession> {
        if !check_owner_thread(self, "thread_sessions") {
            return std::collections::BTreeMap::new();
        }
        let (ledger, node) = lock_recover(&self.runtime).thread_places();
        ledger.map_or_else(std::collections::BTreeMap::new, |ledger| {
            crate::runtime::address_replies(updates, parts, &ledger, (&node, session));
            let mut sessions = crate::runtime::page_sessions(updates, parts, &ledger, &node);
            lock_recover(&self.runtime).name_thread_bots(&mut sessions);
            sessions
        })
    }

    /// Where the conversation of the agent in this machine's pane `pane_id`
    /// is read: its account, by the rule every reader of a pane's account
    /// follows (PRD agent-profiles D-03, B19), and the background session it
    /// went on in; the phone's conversation opens there alone. `None` while
    /// no agent row shows there. One short read under the lock.
    pub fn pane_conversation(&self, pane_id: &str) -> Option<crate::PaneConversation> {
        if !check_owner_thread(self, "pane_conversation") {
            return None;
        }
        lock_recover(&self.runtime).phone_pane_conversation(pane_id)
    }

    /// Prepares the read of the files changed in the checkout `device_id`
    /// holds at `checkout_path`, for the phone's change list (PRD
    /// mobile-companion-ui D-08): one short step under the lock, which finds
    /// the checkout's root and its host. The Git read itself is
    /// [`PreparedChanges::read`], run by the caller off the owner thread.
    /// The error is a code: `checkout_unavailable` or `core_unavailable`.
    pub fn prepare_checkout_changes(
        &self,
        device_id: &str,
        checkout_path: &str,
        committed: bool,
    ) -> Result<PreparedChanges, String> {
        if !check_owner_thread(self, "prepare_checkout_changes") {
            return Err("core_unavailable".to_owned());
        }
        let request = lock_recover(&self.runtime)
            .phone_changes_request(&(device_id.to_owned(), checkout_path.to_owned()))
            .map_err(str::to_owned)?;
        Ok(PreparedChanges { request, committed })
    }

    /// Prepares the read of one changed file of a listed pull request, for
    /// the phone (`Runtime::prepare_pr_file`): one short step under the lock.
    /// The read itself is [`PreparedPrFile::read`], run by the caller off the
    /// owner thread. The error says why, for the log.
    pub fn prepare_pr_file(
        &self,
        workspace_id: &str,
        number: u32,
        head: &str,
        path: &str,
    ) -> Result<PreparedPrFile, String> {
        if !check_owner_thread(self, "prepare_pr_file") {
            return Err("core_unavailable".to_owned());
        }
        lock_recover(&self.runtime).prepare_pr_file(workspace_id, number, head, path)
    }

    pub fn snapshot_delta(&self, have_revision: u64) -> Vec<u8> {
        self.snapshot_delta_payload(have_revision)
            .and_then(|payload| {
                crate::runtime::serialize_snapshot_delta(&payload)
                    .map_err(|error| error.to_string())
            })
            .unwrap_or_default()
    }

    /// Typed ownership crosses the core owner boundary; transports serialize
    /// it after this call, without occupying dispatch or holding Runtime.
    pub fn snapshot_delta_payload(
        &self,
        have_revision: u64,
    ) -> Result<crate::model::SnapshotDeltaPayload, String> {
        if !check_owner_thread(self, "snapshot") {
            notify_change(self);
            return Err("snapshot requested off the core owner thread".to_owned());
        }
        self.notifier.clear_announcement();
        Ok({
            let mut runtime = lock_recover(&self.runtime);
            runtime.snapshot_delta_payload(have_revision)
        })
    }

    pub fn on_change<F>(&self, callback: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        if !check_owner_thread(self, "on_change") {
            notify_change(self);
            return;
        }
        self.notifier.set_callback(Some(Arc::new(callback)));
    }

    pub fn clear_on_change(&self) {
        if !check_owner_thread(self, "on_change") {
            notify_change(self);
            return;
        }
        self.notifier.set_callback(None);
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    #[test]
    fn the_pumps_go_on_after_a_panic_elsewhere_poisoned_the_core_lock() {
        use crate::recover::tests::{panic_under, wait_for_recovery};
        let runtime = std::sync::Arc::new(std::sync::Mutex::new(crate::runtime::tests::runtime()));
        let weak = std::sync::Arc::downgrade(&runtime);
        let changes =
            crate::changes::ChangesPump::spawn(weak.clone(), super::ChangeNotifier::noop());
        for _ in 0..2 {
            panic_under(&runtime);
            wait_for_recovery(&runtime, "the changes pump");
        }
        drop(changes);
        let fetch = crate::fetch::FetchPump::spawn(weak, super::ChangeNotifier::noop());
        for _ in 0..2 {
            panic_under(&runtime);
            wait_for_recovery(&runtime, "the fetch pump");
        }
        drop(fetch);
    }

    /// Review S5, round 2: the phone's registration of a draft card names
    /// the card's thread, whose body is read in before the call, as a Hide
    /// Bot event names its thread; a plain `add` names none.
    #[test]
    fn a_draft_card_s_registration_reads_its_thread_in_first() {
        let add = |payload: serde_json::Value| {
            super::desk_event_threads(
                json!({"schema_version": 1, "kind": "automation_add", "payload": payload})
                    .to_string()
                    .as_bytes(),
            )
        };
        assert_eq!(
            add(json!({"card": {"thread": 7, "item": 3, "draft": 0}, "schedule": {}})),
            vec![7]
        );
        assert!(add(json!({"name": "n", "task": "t"})).is_empty());
    }
    use std::net::{TcpListener, TcpStream};
    use std::time::{Duration, Instant};

    use serde_json::json;

    /// A hang guard, not a speed bound: the device's alias lets `ssh` wait
    /// ten minutes for the greeting and an attempt's sign-in is bounded at
    /// 90 s, so within this guard only the core ends the dial
    /// (with-hide/hide-private#75).
    const ONLY_THE_CORE_ENDS_THE_DIAL: Duration = Duration::from_secs(30);

    /// The listener that stands for the device: its one accept runs on a
    /// thread this value owns, which its drop wakes and joins, so a setup
    /// that fails before the core dials leaves no thread or socket behind.
    struct SilentListener {
        address: std::net::SocketAddr,
        accepted: std::sync::mpsc::Receiver<std::io::Result<TcpStream>>,
        accepting: Option<std::thread::JoinHandle<()>>,
    }

    impl SilentListener {
        fn bind() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let (sender, accepted) = std::sync::mpsc::channel();
            let accepting = std::thread::spawn(move || {
                let _ = sender.send(listener.accept().map(|(peer, _)| peer));
            });
            Self {
                address,
                accepted,
                accepting: Some(accepting),
            }
        }

        /// The connection the core's attempt made, which then waits for the
        /// greeting.
        fn dialed(&self) -> TcpStream {
            self.accepted
                .recv_timeout(ONLY_THE_CORE_ENDS_THE_DIAL)
                .expect("the core never dialed the device")
                .expect("the listener accepts the dial")
        }
    }

    impl Drop for SilentListener {
        fn drop(&mut self) {
            let Some(accepting) = self.accepting.take() else {
                return;
            };
            // An accept still waiting takes this connection and returns.
            if !accepting.is_finished() {
                let _ = TcpStream::connect(self.address);
            }
            if accepting.join().is_err() && !std::thread::panicking() {
                panic!("the listener's accept thread panicked");
            }
        }
    }

    /// A core whose one device is an alias for a listener that takes the
    /// TCP connection and never sends the SSH greeting, and that connection
    /// as the device holds it once the core's attempt dialed it.
    struct SilentDevice {
        core: Option<Box<super::Core>>,
        peer: TcpStream,
        _listener: SilentListener,
        _home: tempfile::TempDir,
        _state: tempfile::TempDir,
    }

    impl SilentDevice {
        fn dialed() -> Self {
            let home = tempfile::tempdir().unwrap();
            let state = tempfile::tempdir().unwrap();
            let listener = SilentListener::bind();
            let ssh = home.path().join(".ssh");
            std::fs::create_dir_all(&ssh).unwrap();
            // `-F` and `HOME` do not move what `ssh` reads from the account's
            // own home, so every key and host file is named here: the dial
            // reads none of the account's (`/` reads on Windows too).
            let private = |name: &str| ssh.join(name).to_string_lossy().replace('\\', "/");
            std::fs::write(
                ssh.join("config"),
                format!(
                    "Host silent\n  HostName 127.0.0.1\n  Port {}\n  User fixture\n  IdentityFile none\n  IdentitiesOnly yes\n  IdentityAgent none\n  UserKnownHostsFile \"{}\"\n  GlobalKnownHostsFile \"{}\"\n  ConnectTimeout 600\n",
                    listener.address.port(),
                    private("known_hosts"),
                    private("known_hosts_global"),
                ),
            )
            .unwrap();
            let core = core_in(home.path(), state.path());
            assert!(core.dispatch_bytes(&event(
                "register_device",
                json!({"id": "silent", "label": "Silent", "ssh_alias": "silent", "host_consent": true}),
            )));
            // The accept is the barrier: the attempt's `ssh` is connected and
            // waits for the greeting.
            let peer = listener.dialed();
            Self {
                core: Some(core),
                peer,
                _listener: listener,
                _home: home,
                _state: state,
            }
        }

        /// The device sees its connection closed: the dial's `ssh` ended.
        /// One still waiting for the greeting would hold it open.
        fn assert_dial_ended(&mut self) {
            self.peer
                .set_read_timeout(Some(ONLY_THE_CORE_ENDS_THE_DIAL))
                .unwrap();
            let mut bytes = [0_u8; 256];
            loop {
                match self.peer.read(&mut bytes) {
                    Ok(0) => return,
                    // The client's own greeting, sent before it waits.
                    Ok(_) => continue,
                    Err(error)
                        if matches!(
                            error.kind(),
                            std::io::ErrorKind::ConnectionReset
                                | std::io::ErrorKind::ConnectionAborted
                        ) =>
                    {
                        return;
                    }
                    Err(error) => panic!("the dial still holds the device's connection: {error}"),
                }
            }
        }
    }

    fn event(kind: &str, payload: serde_json::Value) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "schema_version": crate::SCHEMA_VERSION,
            "kind": kind,
            "payload": payload,
        }))
        .unwrap()
    }

    /// A core over a home and a state folder of its own.
    fn core_in(home: &std::path::Path, state: &std::path::Path) -> Box<super::Core> {
        super::Core::create(
            crate::CoreOptions {
                schema_version: crate::SCHEMA_VERSION,
                home: Some(home.display().to_string()),
                node_id: crate::node::test_node(),
                app_state_path: state.join("core-state.json").display().to_string(),
                host_helper_root: None,
                host_cli_dir: None,
                workspace_views_path: None,
                shortcut_import_path: None,
                local_issues_path: None,
                machine_name: None,
                windows_drives: None,
                account_state_folder: false,
            },
            std::sync::Arc::new(hide_node::Local::new(Some(home.to_path_buf()))),
            None,
            crate::node::test_devices(),
            crate::node::test_terminals().0,
            crate::node::test_terminals().1,
        )
        .expect("a core starts")
    }

    /// What a judged turn hands on reaches both workers the core starts:
    /// its record the links worker, its missed problems, improvements and
    /// failed tools the suggestion records (PRD hide-ai-suggestions D-30).
    #[test]
    fn a_started_core_hands_its_label_worker_both_record_clients() {
        let home = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let core = core_in(home.path(), state.path());
        let labels = core.labels.as_ref().expect("the label services start");
        assert!(labels.ledger.lock().unwrap().is_some(), "the link record");
        assert!(
            labels.suggestions.lock().unwrap().is_some(),
            "the suggestion records"
        );
    }

    #[test]
    fn a_stopping_core_ends_a_dial_to_a_device_that_never_greets() {
        let mut device = SilentDevice::dialed();
        let started = Instant::now();
        drop(device.core.take());
        let stopped = started.elapsed();
        assert!(
            stopped < ONLY_THE_CORE_ENDS_THE_DIAL,
            "the core's stop waited {stopped:?} for the device's dial"
        );
        device.assert_dial_ended();
    }

    #[test]
    fn removing_a_device_ends_its_dial_that_waits_for_a_greeting() {
        let mut device = SilentDevice::dialed();
        let core = device.core.as_ref().unwrap();
        assert!(core.dispatch_bytes(&event("remove_device", json!({"device_id": "silent"}))));
        device.assert_dial_ended();
    }
}

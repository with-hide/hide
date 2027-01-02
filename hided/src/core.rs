//! Owner-thread wrapper around `hide_core::Core`.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

/// How long `hide agent catalog` waits for one read of the model lists
/// (PRD mission fixes (b)): a provider probe is a child process or two,
/// which answers in seconds; past this the catalog answers what it has.
const CATALOG_WAIT: std::time::Duration = std::time::Duration::from_secs(10);
/// How often the catalog asks the core again while a read is on its way.
const CATALOG_POLL: std::time::Duration = std::time::Duration::from_millis(250);

/// Whether a catalog answer says something it reads is still on its way: the
/// model lists, or the test of an agent a definition file adds.
fn catalog_pending(answer: &serde_json::Value) -> bool {
    answer["models_read_pending"] == true || answer["acp_tests_pending"] == true
}
/// How long the one ask of a paired machine's own catalog waits for its
/// answer: that machine's own `CATALOG_WAIT` and the trip both ways, under
/// the 20 s the command waits for the daemon (`workspace_cli`).
const CATALOG_ASK_WITHIN: std::time::Duration = std::time::Duration::from_secs(15);
/// How long `hide <path>` waits for its registration: a device's helper
/// judges the folder within 15 s (`REGISTRABLE_TIMEOUT`), and this machine's
/// opens a workspace in the engine, which answers in seconds.
pub(crate) const PROJECT_OPEN_WAIT: std::time::Duration = std::time::Duration::from_secs(30);
/// How often `hide <path>` reads its receipt again while it waits.
const PROJECT_OPEN_POLL: std::time::Duration = std::time::Duration::from_millis(100);

use hide_core::engine::EngineHandle;
use hide_core::node_access::NodeLink;
use hide_core::workspace_control::{
    Action, ActionMaterial, ActionPreparation, ActionResult, Context, Query, QueryResult, Refusal,
};
use hide_core::{Core, CoreOptions};
use hide_node::terminal::device::DeviceSink;
use hide_node::terminal::engine_panes::LocalPanes;
use hide_node::terminal::holder::{Holders, LocalTerminals};
use hide_node::terminal::router::Router;
use hide_node::terminal::{OutputSink, ReportSink, Service};
use tokio::sync::broadcast;

use crate::terminal_hub::TerminalHub;

pub type SnapshotReply = hide_core::SnapshotDeltaPayload;

/// What a hook's answer is read from: Memory's scopes, the open questions'
/// when the hook asks at a prompt, and the Project's other sessions' when it
/// starts a session.
pub type HookScope = (
    MemoryScopes,
    Option<hide_core::links::agent_asks::GiveScope>,
    Option<hide_core::links::session_brief::BriefScope>,
);

/// The Memories a hook's answer is read from: its project's, or why there is
/// none, and for a Hide Bot seat whose bot's Memory is on, the bot's own,
/// given beside it (ADR 0068).
pub struct MemoryScopes {
    pub project: Result<hide_core::memory_hook::Scope, &'static str>,
    pub bot: Option<hide_core::memory_hook::Scope>,
}

/// A page's parts as the core addressed them, and where the sessions they
/// and the page's letters name run (`Core::thread_sessions`).
pub type ThreadPlaces = (
    std::collections::BTreeMap<String, hide_session::thread::HideCall>,
    std::collections::BTreeMap<String, hide_core::ThreadSession>,
);

enum Command {
    /// A usage event the daemon observed outside the core (a phone's
    /// pairing); the owner thread hands it to the statistics worker it owns.
    ProductEvent(hide_core::product_analytics::Event),
    /// The operator acted from a surface outside the core (a phone); the
    /// core counts the first action of each UTC day.
    PhoneActive(hide_core::product_analytics::PhoneRoad),
    /// A main feature used outside the core (a finished pairing with
    /// another Hide); the core counts the first use of each UTC day.
    FeatureUsed(hide_core::product_analytics::Feature),
    DeliveryHuman {
        reply: Sender<Result<hide_core::delivery::worker::PreparedHuman, String>>,
    },
    /// One short step of the core, run on the owner thread, which answers
    /// through the channel the call holds: what another machine's core
    /// asked of this one or answered it (`crate::peer_core`).
    OnOwner(Box<dyn FnOnce(&hide_core::Core) + Send>),
    DeliveryPrepare {
        device_id: String,
        pane_id: String,
        expected: Context,
        hint: Option<String>,
        command: Box<hide_core::delivery::Command>,
        reply: Sender<Result<hide_core::delivery::worker::Prepared, String>>,
    },
    /// A letter a guest's node kept while this core was away
    /// (`crate::peer_inbox`).
    KeptLetterPrepare {
        device_id: String,
        pane_id: String,
        terminal_id: String,
        command: Box<hide_core::delivery::Command>,
        reply: Sender<Result<hide_core::delivery::worker::KeptLetter, String>>,
    },
    MemoryPrepare {
        device_id: String,
        pane_id: String,
        expected: Context,
        command: hide_core::memory_command::MemoryCommand,
        reply: Sender<Result<hide_core::memory_command::PreparedMemory, String>>,
    },
    PanePrepare {
        device_id: String,
        pane_id: String,
        expected: Context,
        command: hide_core::pane_command::PaneCommand,
        reply: Sender<Result<hide_core::pane_command::Prepared, String>>,
    },
    WorktreeRemove {
        device_id: String,
        pane_id: String,
        expected: Context,
        command: hide_core::worktree_command::WorktreeRemove,
        waited: Option<hide_core::worktree_command::WorktreesRead>,
        reply: Sender<Result<hide_core::worktree_command::RemoveTurn, String>>,
    },
    WorktreeRemovalAnswer {
        id: u64,
        reply: Sender<Option<hide_core::worktree_command::RemovalEnd>>,
    },
    WorktreesReadLanded {
        read: hide_core::worktree_command::WorktreesRead,
        reply: Sender<bool>,
    },
    Mission {
        device_id: String,
        pane_id: String,
        expected: Context,
        command: hide_core::missions::MissionCommand,
        reply: Sender<Result<serde_json::Value, String>>,
    },
    Plan {
        device_id: String,
        pane_id: String,
        expected: Context,
        command: hide_core::plans::PlanCommand,
        proofs: hide_core::plans::Proofs,
        reply: Sender<Result<hide_core::plans::PlanTurn, String>>,
    },
    Todo {
        device_id: String,
        pane_id: String,
        context: Context,
        request_id: String,
        command: hide_core::todos::TodoCommand,
        reply: Sender<Result<serde_json::Value, String>>,
    },
    PlanContext {
        device_id: String,
        pane_id: String,
        reply: Sender<Option<hide_agent_hooks::plan_record::PlanContext>>,
    },
    HookStatus {
        device_id: String,
        pane_id: String,
        report: hide_node_link::panes::HookStatusReport,
        lineage: Option<Vec<hide_agent_hooks::hook_request::ExecProcess>>,
        reply: Sender<Result<Option<hide_core::engine::SavedWait>, &'static str>>,
    },
    AgentExec {
        device_id: String,
        pane_id: String,
        report: hide_core::engine::AgentExecReport,
        reply: Sender<Result<(), &'static str>>,
    },
    ExecStart {
        device_id: String,
        pane_id: String,
        attempt: String,
        reply: Sender<Result<hide_core::ExecAsk, &'static str>>,
    },
    /// A read of the operator's agent definition folder, made off the owner
    /// thread.
    AgentDefinitions {
        home: std::path::PathBuf,
        read: Result<hide_agent_adapter::definition::Catalog, String>,
    },
    AgentProfile {
        device_id: String,
        command: hide_core::agent_profiles::ProfileCommand,
        reply: Sender<Result<hide_core::agent_profiles::Prepared, String>>,
    },
    Store {
        device_id: String,
        pane_id: String,
        command: hide_core::store_command::StoreCommand,
        reply: Sender<Result<hide_core::store_command::Prepared, String>>,
    },
    AgentCatalog {
        device_id: String,
        machine: Option<String>,
        /// The caller's wait for a model-list read is over.
        timed_out: bool,
        reply: Sender<Result<hide_core::core_calls::Catalog, String>>,
    },
    Ps {
        device_id: String,
        pane_id: String,
        all: bool,
        reply: Sender<Result<serde_json::Value, String>>,
    },
    Access {
        call: hide_core::access::Call,
        reply: Sender<Result<serde_json::Value, String>>,
    },
    DeskThreadCall {
        call: hide_core::DeskThreadCall,
        surface: hide_core::product_analytics::ActiveSurface,
        reply: Sender<Result<hide_core::DeskThreadAnswer, String>>,
    },
    DeskThread {
        device: String,
        caller: String,
        command: hide_core::DeskThreadCommand,
        reply: Sender<Result<hide_core::DeskThreadAnswer, String>>,
    },
    DeskTalk {
        caller: String,
        send: hide_core::DeskThreadSend,
        reply: Sender<Result<hide_core::DeskThreadAnswer, String>>,
    },
    DeskCallerConversation {
        caller: String,
        reply: Sender<Option<hide_core::DeskCallerConversation>>,
    },
    DeskScreenAsk {
        device: String,
        caller: String,
        id: String,
        host: String,
        ask: hide_core::ScreenAsk,
        reply: Sender<Result<serde_json::Value, String>>,
    },
    Automation {
        call: hide_core::automations::Call,
        /// The screen a window's or a view's call was sent from; none for a
        /// tool's or a phone's (`hide_core::Core::automation_from`).
        screen: Option<hide_core::LookScreen>,
        /// A pane command's capability id (`hide_core::Core::automation_with`).
        caller: Option<String>,
        reply: Sender<Result<serde_json::Value, String>>,
    },
    IdleHolds {
        reply: Sender<[Arc<std::sync::atomic::AtomicBool>; 2]>,
    },
    BotRelayDemand {
        reply: Sender<tokio::sync::watch::Receiver<hide_core::access::BotRelayDemand>>,
    },
    AgentSleep {
        device_id: String,
        pane_id: String,
        expected: Context,
        id: String,
        actor: Option<String>,
        reply: Sender<Result<serde_json::Value, String>>,
    },
    AgentArchive {
        device_id: String,
        pane_id: String,
        expected: Context,
        id: String,
        actor: Option<String>,
        reply: Sender<Result<serde_json::Value, String>>,
    },
    AgentSwitch {
        device_id: String,
        pane_id: String,
        expected: Context,
        id: String,
        actor: Option<String>,
        profile: String,
        check: bool,
        reply: Sender<Result<serde_json::Value, String>>,
    },
    Device {
        device_id: String,
        command: hide_core::device_command::DeviceCommand,
        reply: Sender<Result<hide_core::core_calls::DeviceAnswer, String>>,
    },
    ProjectOpen {
        device_id: String,
        path: String,
        request_id: String,
        unheld: hide_core::project_open::Unheld,
        /// The pane the command ran in, when it ran in one.
        caller: Option<String>,
        reply: Sender<Result<(), String>>,
    },
    ProjectOpenReceipt {
        request_id: String,
        reply: Sender<Option<hide_core::project_open::ProjectOpenReceipt>>,
    },
    SetFileRoots {
        roots: Vec<(std::path::PathBuf, std::fs::File)>,
        reply: Sender<Result<(), String>>,
    },
    SetDesk {
        platform: Arc<dyn hide_core::desk::DeskPlatform>,
        reply: Sender<()>,
    },
    SetHerdrImport {
        machine: Arc<dyn hide_core::herdr_import::Machine>,
    },
    HerdrImportShown {
        reply: Sender<Option<hide_core::HerdrImportSnapshot>>,
    },
    Dispatch {
        event: Vec<u8>,
        /// The screen a client's event was sent from; none for the
        /// daemon's own (`hide_core::Core::dispatch_bytes_from`).
        screen: Option<hide_core::LookScreen>,
        reply: Sender<Result<(), String>>,
    },
    DeviceChannel {
        device_id: String,
        reply: Sender<Result<Arc<dyn NodeLink>, String>>,
    },
    WorkspaceRemoteRoutes {
        reply: Sender<Vec<hide_core::WorkspaceRemoteRoute>>,
    },
    RegisteredPaths {
        device_id: String,
        reply: Sender<Vec<String>>,
    },
    DeskFilesInUse {
        reply: Sender<Vec<String>>,
    },
    DeskHoldFiles {
        files: Vec<hide_core::DeskAttachment>,
        reply: Sender<()>,
    },
    InputFilesInUse {
        reply: Sender<Vec<String>>,
    },
    InputWaits {
        pane_id: String,
        reply: Sender<bool>,
    },
    InputQueue {
        pane_id: String,
        reply: Sender<Option<serde_json::Value>>,
    },
    Leftover {
        pane_id: String,
        reply: Sender<Option<serde_json::Value>>,
    },
    ComposerKind {
        pane_id: String,
        reply: Sender<String>,
    },
    QueueInput {
        pane_id: String,
        text: String,
        paths: Vec<String>,
        bytes: u64,
        stage_id: String,
        reply: Sender<Result<u64, String>>,
    },
    Interrupt {
        pane_id: String,
        step: hide_core::InterruptStep,
        reply: Sender<Result<Vec<String>, String>>,
    },
    DeviceEngine {
        device_id: String,
        reply: Sender<Option<EngineHandle>>,
    },
    InputAttach {
        device_id: String,
        reply: Sender<Option<hide_core::operator_input::Attach>>,
    },
    /// Who answers a call proved only by its folder (D-55).
    FolderCall {
        folder: String,
        reply: Sender<hide_core::guest_panes::FolderCall>,
    },
    /// The Views a pane's agent has open, for a phone's 볼 것 tab.
    AgentLooks {
        pane_id: String,
        reply: Sender<Result<Option<hide_core::LookViews>, String>>,
    },
    /// The Views of what a Hide Bot thread's sessions made, for a phone.
    ThreadLooks {
        thread: u64,
        reply: Sender<Result<Option<hide_core::LookViews>, String>>,
    },
    /// Where a pane's agent's conversation is read, for a phone's.
    PaneConversation {
        pane_id: String,
        reply: Sender<Option<hide_core::PaneConversation>>,
    },
    /// Where the sessions a page of a thread names run, for a phone's
    /// conversation, with its parts as the core addressed them.
    ThreadSessions {
        session: String,
        updates: Vec<serde_json::Value>,
        parts: std::collections::BTreeMap<String, hide_session::thread::HideCall>,
        reply: Sender<ThreadPlaces>,
    },
    /// A checkout's change-list read, prepared under the lock; the Git read
    /// runs where the caller runs it, never on the owner thread.
    CheckoutChanges {
        device_id: String,
        checkout_path: String,
        committed: bool,
        reply: Sender<Result<hide_core::PreparedChanges, String>>,
    },
    /// One changed file of a pull request, prepared as a change list is; its
    /// host is asked where the caller runs the read.
    PrFile {
        workspace_id: String,
        number: u32,
        head: String,
        path: String,
        reply: Sender<Result<hide_core::PreparedPrFile, String>>,
    },
    InputGate {
        reply: Sender<Arc<hide_core::input_gate::PaneInputGate>>,
    },
    InboundRefusal {
        node: String,
        reply: Sender<Option<String>>,
    },
    DeviceSwitchSource {
        device: String,
        reply: Sender<Result<hide_core::DeviceSwitchSource, &'static str>>,
    },
    DeviceSwitchLanded {
        device: String,
        key: String,
        reply: Sender<Option<bool>>,
    },
    DeviceTerminals {
        device: String,
        reply: Sender<Option<usize>>,
    },
    InboundNode {
        node: String,
        label: String,
        arrived: hide_core::remote::Arrived,
        reply: Sender<Result<(), String>>,
    },
    BrowserRouteSource {
        device_id: String,
        checkout_path: String,
        view_id: String,
        load: u64,
        reply: Sender<Option<hide_core::workspace_control::BrowserRouteSource>>,
    },
    OutsideGrants {
        reply: Sender<std::collections::HashMap<String, bool>>,
    },
    WorkspaceQuery {
        device_id: String,
        pane_id: String,
        query: Query,
        reply: Sender<Result<QueryResult, Refusal>>,
    },
    LinksScope {
        context: Context,
        reply: Sender<Option<hide_core::links::query::Scope>>,
    },
    DeskGrantLive {
        device_id: String,
        grant: u64,
        reply: Sender<bool>,
    },
    /// `hide session`: the runtime's part, each asked once under its lock.
    Session(SessionAsk),
    MemoryScope {
        context: Context,
        /// The pane the hook runs in, as it names itself.
        pane: String,
        /// The pane and the prompt's session, when the hook asks at a prompt.
        asks: Option<(String, String)>,
        /// The pane and the session it starts, when the hook starts one.
        brief: Option<(String, String)>,
        reply: Sender<HookScope>,
    },
    FoldAsk {
        device_id: String,
        pane_id: String,
        expected: Context,
        id: String,
        reply: Sender<Result<hide_core::links::agent_asks::FoldScope, String>>,
    },
    WorkspaceAction {
        device_id: String,
        pane_id: String,
        expected: Context,
        request_id: String,
        action: Action,
        material: Box<Result<Option<ActionMaterial>, Refusal>>,
        reply: Sender<Result<ActionResult, Refusal>>,
    },
    WorkspacePrepare {
        device_id: String,
        pane_id: String,
        expected: Context,
        request_id: String,
        action: Action,
        reply: Sender<Result<ActionPreparation, Refusal>>,
    },
    Snapshot {
        have_revision: u64,
        reply: Sender<Result<SnapshotReply, String>>,
    },
    Shutdown,
}

pub struct CoreHandle {
    /// The machine the core runs on, named in every key for this machine.
    node: hide_core::node::NodeId,
    commands: Sender<Command>,
    pub notify: broadcast::Sender<()>,
    /// Every node's terminals: a screen's keys and views go here directly,
    /// never through the core (PRD core-host-node-terminal D-05).
    pub terminals: Arc<Router>,
    /// The output every node's terminals produce, as each screen reads it.
    pub hub: Arc<TerminalHub>,
    /// What every pane's output reaches: the hub, and the terminals relay
    /// of each linked node (`relay`).
    pub outputs: Arc<crate::relay::ScreenOutputs>,
    /// The core's state folder, which holds the Hide global instruction a
    /// session start reads without the owner thread.
    state_dir: std::path::PathBuf,
    /// The home whose agent definition folder is read at start and on each
    /// `hide agent catalog` (PRD engine-bundle-3-core-owns B1, D-17).
    definitions_home: std::path::PathBuf,
    /// This machine's engine, the same one the core holds: a pane's proof
    /// and a phone's read ask it without the owner thread or the runtime
    /// lock.
    engine: EngineHandle,
    /// This machine's pane holders: the daemon lives while one of their
    /// panes may still run (PRD engine-bundle-3-core-owns D-10).
    holders: Arc<Holders>,
    /// What a shutdown ends, taken out by the first one, so a second
    /// shutdown or the `Drop` after it finds nothing left to close.
    running: Mutex<Option<Running>>,
    /// What holds the daemon's idle exit, read without the owner thread:
    /// whether any automation is on (PRD automations D-19), and whether a
    /// bot is at work (ADR 0007, Lifetime).
    idle_holds: [Arc<std::sync::atomic::AtomicBool>; 2],
    /// What the bots want of the relay and of the idle exit, watched by
    /// Mobile without waiting on the owner thread.
    bot_relay_demand: tokio::sync::watch::Receiver<hide_core::access::BotRelayDemand>,
}

/// The core's owner thread and this machine's terminal service, which
/// `terminals` routes its panes to; the service is closed with the core,
/// since what else holds the router may outlive it.
struct Running {
    thread: JoinHandle<()>,
    local: Arc<Service>,
}

impl CoreHandle {
    /// The machine the core runs on.
    pub fn node(&self) -> &hide_core::node::NodeId {
        &self.node
    }

    /// Counts a usage event the daemon observed outside the core; the
    /// statistics worker drops it while usage statistics are off.
    pub fn capture_product_event(&self, event: hide_core::product_analytics::Event) {
        let _ = self.commands.send(Command::ProductEvent(event));
    }

    /// Tells the core the operator acted from a phone over `road`; the core
    /// sends `hide_active` for the first such action of a UTC day.
    pub fn note_phone_active(&self, road: hide_core::product_analytics::PhoneRoad) {
        let _ = self.commands.send(Command::PhoneActive(road));
    }

    /// Tells the core a main feature was used outside it; the core sends
    /// `hide_feature_used` for the first such use of a UTC day.
    pub fn note_feature_used(&self, feature: hide_core::product_analytics::Feature) {
        let _ = self.commands.send(Command::FeatureUsed(feature));
    }

    /// The core's state folder.
    pub fn state_dir(&self) -> &std::path::Path {
        &self.state_dir
    }

    /// The account home this core runs for, including an isolated fixture's.
    pub(crate) fn home(&self) -> &std::path::Path {
        &self.definitions_home
    }

    pub fn prepare_delivery_human(
        &self,
    ) -> Result<hide_core::delivery::worker::PreparedHuman, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::DeliveryHuman { reply })
            .map_err(|_| "delivery_unavailable")?;
        result.recv().map_err(|_| "delivery_unavailable")?
    }

    pub fn prepare_delivery(
        &self,
        device: &str,
        pane: &str,
        expected: &Context,
        hint: Option<String>,
        command: hide_core::delivery::Command,
    ) -> Result<hide_core::delivery::worker::Prepared, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::DeliveryPrepare {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                expected: expected.clone(),
                hint,
                command: Box::new(command),
                reply,
            })
            .map_err(|_| "delivery_unavailable".to_owned())?;
        result
            .recv()
            .map_err(|_| "delivery_unavailable".to_owned())?
    }

    /// Runs `ask` on the owner thread and answers with what it returned.
    fn on_owner<T: Send + 'static>(
        &self,
        ask: impl FnOnce(&hide_core::Core) -> T + Send + 'static,
    ) -> Result<T, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::OnOwner(Box::new(move |core| {
                let _ = reply.send(ask(core));
            })))
            .map_err(|_| "delivery_unavailable".to_owned())?;
        result.recv().map_err(|_| "delivery_unavailable".to_owned())
    }

    /// Hands each settled screen question to `callback`, off the owner
    /// thread's lock (`Core::on_screen_answer`, mission-156 takeover).
    pub fn on_screen_answer(
        &self,
        callback: impl Fn(hide_core::ScreenAnswer) + Send + Sync + 'static,
    ) {
        let _ = self.on_owner(move |core| core.on_screen_answer(callback));
    }

    /// Takes down the screen questions still waiting (`Core::desk_withdraw_screen_asks`).
    pub fn desk_withdraw_screen_asks(&self, live: Vec<String>, before_ms: u64) -> usize {
        self.on_owner(move |core| core.desk_withdraw_screen_asks(&live, before_ms))
            .unwrap_or(0)
    }

    /// Takes down screen request `id`'s question (`Core::desk_withdraw_screen_ask`).
    pub fn desk_withdraw_screen_ask(&self, id: String) -> usize {
        self.on_owner(move |core| core.desk_withdraw_screen_ask(&id))
            .unwrap_or(0)
    }

    /// Gives the core its connection to the other machines' cores.
    pub fn set_core_link(&self, link: Arc<dyn hide_core::core_calls::CoreLink>) {
        let _ = self.on_owner(move |core| core.set_core_link(link));
    }

    /// What the page stills worker has to do (`Core::page_still_work`).
    pub fn page_still_work(&self, seen: Option<u64>) -> Result<hide_core::StillWork, String> {
        self.on_owner(move |core| core.page_still_work(seen))
    }

    /// Hands the core picture `name` of the page `ask` asked for
    /// (`Core::keep_page_still`); refused when its link is gone.
    pub fn keep_page_still(
        &self,
        ask: hide_core::StillAsk,
        name: String,
        at_unix_ms: u64,
    ) -> Result<(), String> {
        self.on_owner(move |core| core.keep_page_still(&ask, &name, at_unix_ms))?
    }

    /// The letters that wait to go to the core of machine `key`
    /// (`Core::core_outbox`); none when the core cannot be asked.
    pub fn core_outbox(&self, key: &str) -> hide_core::core_calls::Outbox {
        let key = key.to_owned();
        self.on_owner(move |core| core.core_outbox(&key))
            .unwrap_or_default()
    }

    /// What of this machine's bots waits to go to the core of machine `key`
    /// (`Core::bot_outbox`).
    pub fn bot_outbox(&self, key: &str, granted: bool) -> hide_core::core_calls::BotOutbox {
        let key = key.to_owned();
        self.on_owner(move |core| core.bot_outbox(&key, granted))
            .unwrap_or_default()
    }

    /// A message about bots the core of machine `key` sent
    /// (`Core::bot_message`); none when the owner thread is gone.
    pub fn bot_message(
        &self,
        key: &str,
        granted: bool,
        message: hide_peer::protocol::core::CoreMessage,
    ) -> Option<hide_core::core_calls::BotTaking> {
        let key = key.to_owned();
        self.on_owner(move |core| core.bot_message(&key, granted, message))
            .ok()
    }

    /// A bot of machine `key`, at work for a thread here, calls a bot in it
    /// (`Core::core_bot_call`).
    pub fn core_bot_call(
        &self,
        key: &str,
        call: serde_json::Value,
    ) -> Result<hide_core::DeskThreadAnswer, String> {
        let key = key.to_owned();
        self.on_owner(move |core| core.core_bot_call(&key, call))?
    }

    /// A letter the core of machine `key` sent (`Core::prepare_core_letter`).
    pub fn prepare_core_letter(
        &self,
        key: &str,
        letter: hide_core::core_calls::Letter,
    ) -> Result<hide_core::core_calls::Taking, String> {
        let key = key.to_owned();
        self.on_owner(move |core| core.prepare_core_letter(&key, letter))?
    }

    /// What the core of machine `key` answered for this core's letter `id`
    /// (`Core::core_letter_answered`).
    pub fn core_letter_answered(
        &self,
        key: &str,
        id: &str,
        outcome: hide_core::core_calls::Outcome,
    ) -> Option<hide_core::core_calls::Settle> {
        let (key, id) = (key.to_owned(), id.to_owned());
        self.on_owner(move |core| core.core_letter_answered(&key, &id, outcome))
            .ok()
            .flatten()
    }

    /// A read or a start the core of machine `key` asked for
    /// (`Core::prepare_core_call`).
    pub fn prepare_core_call(
        &self,
        key: &str,
        from: hide_core::core_calls::Party,
        asked: hide_core::core_calls::Asked,
    ) -> Result<hide_core::core_calls::Call, String> {
        let key = key.to_owned();
        self.on_owner(move |core| core.prepare_core_call(&key, &from, asked))?
    }

    /// This machine's settings for machine `key` to copy
    /// (`Core::core_settings`).
    pub fn core_settings(&self, key: &str) -> Result<serde_json::Value, String> {
        let key = key.to_owned();
        self.on_owner(move |core| core.core_settings(&key))?
    }

    /// This machine's store for machine `key` to take in, as the JSON that
    /// crosses (`Core::core_store`): asked on the core's thread, waited for
    /// at most `within` on the caller's.
    pub fn core_store(&self, key: &str, within: std::time::Duration) -> Result<Vec<u8>, String> {
        let key = key.to_owned();
        self.on_owner(move |core| core.core_store(&key))??
            .run(within)
    }

    /// This machine's usage days for machine `key` (`Core::core_usage`):
    /// admitted on the core's thread, the answer built on the caller's.
    pub fn core_usage(
        &self,
        key: &str,
        ask: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let key = key.to_owned();
        self.on_owner(move |core| core.core_usage(&key))??.run(ask)
    }

    /// A letter a guest's node kept while this core was away, as the
    /// command its sender would have run (`Core::prepare_kept_letter`).
    pub fn prepare_kept_letter(
        &self,
        device: &str,
        pane: &str,
        terminal: &str,
        command: hide_core::delivery::Command,
    ) -> Result<hide_core::delivery::worker::KeptLetter, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::KeptLetterPrepare {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                terminal_id: terminal.to_owned(),
                command: Box::new(command),
                reply,
            })
            .map_err(|_| "delivery_unavailable".to_owned())?;
        result
            .recv()
            .map_err(|_| "delivery_unavailable".to_owned())?
    }

    /// Checks a `hide memory` caller on the owner thread; the command runs
    /// on the caller's blocking task.
    pub fn prepare_memory(
        &self,
        device: &str,
        pane: &str,
        expected: &Context,
        command: hide_core::memory_command::MemoryCommand,
    ) -> Result<hide_core::memory_command::PreparedMemory, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::MemoryPrepare {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                expected: expected.clone(),
                command,
                reply,
            })
            .map_err(|_| "memory_unavailable".to_owned())?;
        result.recv().map_err(|_| "memory_unavailable".to_owned())?
    }

    /// Admits a `hide pane`, `hide agent read` or `hide checkout purpose`
    /// caller on the owner thread; the command's engine calls run on the
    /// caller's blocking task.
    pub fn prepare_pane(
        &self,
        device: &str,
        pane: &str,
        expected: &Context,
        command: hide_core::pane_command::PaneCommand,
    ) -> Result<hide_core::pane_command::Prepared, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::PanePrepare {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                expected: expected.clone(),
                command,
                reply,
            })
            .map_err(|_| "pane_unavailable".to_owned())?;
        result.recv().map_err(|_| "pane_unavailable".to_owned())?
    }

    /// `hide checkout remove`: starts the removal on the owner thread,
    /// then reads its record there again on each change the core announces,
    /// until it ends. Where the core's last read of the worktrees does not
    /// settle the command, it is judged once more on a read made after it
    /// ([`hide_core::worktree_command::RemoveTurn`]). The wait runs on the
    /// caller's blocking task, which is inside the daemon's runtime, and
    /// holds no lock between reads; a removal that outlasts it keeps
    /// running, and the same command waits for it again.
    pub fn worktree_remove(
        &self,
        device: &str,
        pane: &str,
        expected: &Context,
        command: hide_core::worktree_command::WorktreeRemove,
    ) -> Result<serde_json::Value, String> {
        use hide_core::worktree_command::{READ_WAIT, REMOVE_WAIT, RemoveTurn};
        let unavailable = || "worktree_remove_worker_unavailable".to_owned();
        // Subscribed before the start, so the change that ends the removal
        // cannot land between a read and the wait for the next one.
        let mut changes = self.notify.subscribe();
        let runtime = tokio::runtime::Handle::try_current().map_err(|_| unavailable())?;
        let deadline = std::time::Instant::now() + REMOVE_WAIT;
        // Whether a change was announced before `until`.
        let mut changed = |until: std::time::Instant| -> Result<bool, String> {
            let remaining = until.saturating_duration_since(std::time::Instant::now());
            match runtime.block_on(tokio::time::timeout(remaining, changes.recv())) {
                Err(_) => Ok(false),
                Ok(Ok(()) | Err(broadcast::error::RecvError::Lagged(_))) => Ok(true),
                Ok(Err(broadcast::error::RecvError::Closed)) => Err(unavailable()),
            }
        };
        let mut waited = None;
        loop {
            let (reply, result) = mpsc::channel();
            self.commands
                .send(Command::WorktreeRemove {
                    device_id: device.to_owned(),
                    pane_id: pane.to_owned(),
                    expected: expected.clone(),
                    command: command.clone(),
                    waited: waited.clone(),
                    reply,
                })
                .map_err(|_| unavailable())?;
            match result.recv().map_err(|_| unavailable())?? {
                RemoveTurn::Read(read) => {
                    let until = deadline.min(std::time::Instant::now() + READ_WAIT);
                    loop {
                        let (reply, result) = mpsc::channel();
                        self.commands
                            .send(Command::WorktreesReadLanded {
                                read: read.clone(),
                                reply,
                            })
                            .map_err(|_| unavailable())?;
                        if result.recv().map_err(|_| unavailable())? {
                            break;
                        }
                        // Nothing says whether the folder is there.
                        if !changed(until)? {
                            return Err("worktree_remove_result_unknown".to_owned());
                        }
                    }
                    waited = Some(read);
                }
                RemoveTurn::Removal(id) => {
                    let end = loop {
                        let (reply, result) = mpsc::channel();
                        self.commands
                            .send(Command::WorktreeRemovalAnswer { id, reply })
                            .map_err(|_| unavailable())?;
                        if let Some(end) = result.recv().map_err(|_| unavailable())? {
                            break end;
                        }
                        if !changed(deadline)? {
                            return Err("worktree_remove_pending".to_owned());
                        }
                    };
                    if waited.is_some() || !end.misread {
                        return end.answer;
                    }
                }
            }
        }
    }

    /// Runs a Conductor's `hide mission` command on the owner thread.
    pub fn mission(
        &self,
        device: &str,
        pane: &str,
        expected: &Context,
        command: hide_core::missions::MissionCommand,
    ) -> Result<serde_json::Value, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::Mission {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                expected: expected.clone(),
                command,
                reply,
            })
            .map_err(|_| "mission_unavailable".to_owned())?;
        result
            .recv()
            .map_err(|_| "mission_unavailable".to_owned())?
    }

    /// Runs a `hide task` command on the owner thread. A change whose
    /// evidence needs reading (a step's pull request or file, PRD
    /// hide-plan-delegate D-19) has it read here, on the caller's request
    /// thread, and is asked again with what was read; a plan that moved in
    /// between is judged again, and a change still asking after three rounds
    /// is answered as unconfirmed.
    pub fn plan(
        &self,
        device: &str,
        pane: &str,
        expected: &Context,
        command: hide_core::plans::PlanCommand,
    ) -> Result<serde_json::Value, String> {
        let mut proofs = hide_core::plans::Proofs::default();
        let mut owed = None;
        for _ in 0..3 {
            let (reply, result) = mpsc::channel();
            self.commands
                .send(Command::Plan {
                    device_id: device.to_owned(),
                    pane_id: pane.to_owned(),
                    expected: expected.clone(),
                    command: command.clone(),
                    proofs: proofs.clone(),
                    reply,
                })
                .map_err(|_| "plan_unavailable".to_owned())?;
            match result.recv().map_err(|_| "plan_unavailable".to_owned())?? {
                hide_core::plans::PlanTurn::Answered { answer, .. } => return Ok(answer),
                hide_core::plans::PlanTurn::Prove(proof) => {
                    proof.run(&mut proofs);
                    owed = Some(proof);
                }
            }
        }
        // The plan kept moving under three rounds of reads: refuse with the
        // evidence still owed, as a read that failed is refused.
        Err(owed.map_or_else(
            || "plan_unavailable".to_owned(),
            |proof| proof.unconfirmed(),
        ))
    }

    /// Runs a `hide todo` command on the owner thread.
    pub fn todo(
        &self,
        device: &str,
        pane: &str,
        context: &Context,
        request_id: &str,
        command: hide_core::todos::TodoCommand,
    ) -> Result<serde_json::Value, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::Todo {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                context: context.clone(),
                request_id: request_id.to_owned(),
                command,
                reply,
            })
            .map_err(|_| "todo_unavailable".to_owned())?;
        result.recv().map_err(|_| "todo_unavailable".to_owned())?
    }

    /// The pane's plan summary for its prompt hook, on the owner thread;
    /// none when the core cannot say.
    pub fn plan_context(
        &self,
        device: &str,
        pane: &str,
    ) -> Option<hide_agent_hooks::plan_record::PlanContext> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::PlanContext {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                reply,
            })
            .ok()?;
        result.recv().ok()?
    }

    /// What a pane's agent hook reported, recorded on the owner thread, and
    /// the wait for the engine's write of a session it named, which the
    /// caller waits on (`hide_core::Core::hook_status`).
    pub fn hook_status(
        &self,
        device: &str,
        pane: &str,
        report: hide_node_link::panes::HookStatusReport,
        lineage: Option<Vec<hide_agent_hooks::hook_request::ExecProcess>>,
    ) -> Result<Option<hide_core::engine::SavedWait>, &'static str> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::HookStatus {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                report,
                lineage,
                reply,
            })
            .map_err(|_| "hook_status_unavailable")?;
        result.recv().map_err(|_| "hook_status_unavailable")?
    }

    /// What `hide agent exec` in a pane reported of its profile's start,
    /// handed to the pane's engine on the owner thread.
    pub fn agent_exec(
        &self,
        device: &str,
        pane: &str,
        report: hide_core::engine::AgentExecReport,
    ) -> Result<(), &'static str> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::AgentExec {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                report,
                reply,
            })
            .map_err(|_| "agent_exec_unavailable")?;
        result.recv().map_err(|_| "agent_exec_unavailable")?
    }

    /// What `hide agent exec` in a pane asks for its profile before it
    /// checks its program: planned on the owner thread, then asked of the
    /// pane's machine on the caller's thread, so no node call waits there.
    pub fn exec_start(
        &self,
        device: &str,
        pane: &str,
        attempt: &str,
    ) -> Result<hide_node_link::panes::ExecProfile, &'static str> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::ExecStart {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                attempt: attempt.to_owned(),
                reply,
            })
            .map_err(|_| "agent_exec_unavailable")?;
        let ask = result.recv().map_err(|_| "agent_exec_unavailable")??;
        Ok(ask.ask())
    }

    /// `hide agent catalog`, read on the owner thread. While the core says a
    /// read of the model lists, or the test of an agent a definition file
    /// adds, is on its way (`catalog_pending`), the answer is asked again
    /// every `CATALOG_POLL` until it landed or `CATALOG_WAIT` is over, off
    /// the owner thread and the runtime lock; the last ask says the wait is
    /// over, so an unread list is answered as `models_read_timeout` and a
    /// test still running as `pending`.
    #[allow(clippy::disallowed_methods)] // a production wait for the core's read, bounded by CATALOG_WAIT
    pub fn agent_catalog(
        &self,
        device: &str,
        machine: Option<String>,
    ) -> Result<serde_json::Value, String> {
        // A file the operator edited is read on this ask.
        self.read_agent_definitions();
        let deadline = std::time::Instant::now() + CATALOG_WAIT;
        loop {
            let timed_out = std::time::Instant::now() >= deadline;
            let answer = match self.agent_catalog_once(device, machine.clone(), timed_out)? {
                hide_core::core_calls::Catalog::Answer(answer) => answer,
                // A paired machine's catalog is its own core's, asked once,
                // here, off the owner thread and the runtime lock; that
                // machine waits for its own model read (with-hide/hide#3747).
                hide_core::core_calls::Catalog::Asked(ask) => return ask.run(CATALOG_ASK_WITHIN),
            };
            if timed_out || !catalog_pending(&answer) {
                return Ok(answer);
            }
            std::thread::sleep(
                CATALOG_POLL.min(deadline.saturating_duration_since(std::time::Instant::now())),
            );
        }
    }

    /// This machine's own agent catalog, for the paired machine `key` that
    /// opens it (`hide agent catalog --device` there, with-hide/hide#3747),
    /// waited for as [`Self::agent_catalog`] waits for its own caller.
    #[allow(clippy::disallowed_methods)] // a production wait for the core's read, bounded by CATALOG_WAIT
    pub fn core_catalog(&self, key: &str) -> Result<serde_json::Value, String> {
        self.read_agent_definitions();
        let deadline = std::time::Instant::now() + CATALOG_WAIT;
        loop {
            let timed_out = std::time::Instant::now() >= deadline;
            let asked = key.to_owned();
            let answer = self.on_owner(move |core| core.core_catalog(&asked, timed_out))??;
            if timed_out || !catalog_pending(&answer) {
                return Ok(answer);
            }
            std::thread::sleep(
                CATALOG_POLL.min(deadline.saturating_duration_since(std::time::Instant::now())),
            );
        }
    }

    /// What a path is among this machine's projects, for the paired machine
    /// `key` that asked (with-hide/hide#3755).
    pub fn core_project(
        &self,
        key: &str,
        command: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let asked = key.to_owned();
        self.on_owner(move |core| core.core_project(&asked, &command))??
            .run()
    }

    /// Read the operator's agent definition folder here, off the owner
    /// thread and the runtime lock, and hand the result to the core.
    fn read_agent_definitions(&self) {
        let home = &self.definitions_home;
        let read = hide_kit::agent_definitions::read(home);
        let _ = self.commands.send(Command::AgentDefinitions {
            home: home.clone(),
            read,
        });
    }

    fn agent_catalog_once(
        &self,
        device: &str,
        machine: Option<String>,
        timed_out: bool,
    ) -> Result<hide_core::core_calls::Catalog, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::AgentCatalog {
                device_id: device.to_owned(),
                machine,
                timed_out,
                reply,
            })
            .map_err(|_| "catalog_unavailable".to_owned())?;
        result
            .recv()
            .map_err(|_| "catalog_unavailable".to_owned())?
    }

    /// `hide agent profile`, planned on the owner thread; the caller runs
    /// the plan (`Prepared::run`) on its own.
    pub fn prepare_agent_profile(
        &self,
        device: &str,
        command: hide_core::agent_profiles::ProfileCommand,
    ) -> Result<hide_core::agent_profiles::Prepared, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::AgentProfile {
                device_id: device.to_owned(),
                command,
                reply,
            })
            .map_err(|_| hide_core::agent_profiles::UNANSWERED.to_owned())?;
        result
            .recv()
            .map_err(|_| hide_core::agent_profiles::UNANSWERED.to_owned())?
    }

    /// `hide skill` / `hide mcp`, planned on the owner thread; the caller
    /// waits on the plan (`Prepared::run`) on its own.
    pub fn prepare_store(
        &self,
        device: &str,
        pane: &str,
        command: hide_core::store_command::StoreCommand,
    ) -> Result<hide_core::store_command::Prepared, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::Store {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                command,
                reply,
            })
            .map_err(|_| hide_core::store_command::UNAVAILABLE.to_owned())?;
        result
            .recv()
            .map_err(|_| hide_core::store_command::UNAVAILABLE.to_owned())?
    }

    /// `hide agent sleep`, run on the owner thread.
    pub fn agent_sleep(
        &self,
        device: &str,
        pane: &str,
        expected: &Context,
        id: String,
        actor: Option<String>,
    ) -> Result<serde_json::Value, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::AgentSleep {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                expected: expected.clone(),
                id,
                actor,
                reply,
            })
            .map_err(|_| "agent_unavailable".to_owned())?;
        result.recv().map_err(|_| "agent_unavailable".to_owned())?
    }

    /// `hide agent switch`, run on the owner thread; `check` only asks how the
    /// caller's switch stands.
    #[allow(clippy::too_many_arguments)]
    pub fn agent_switch(
        &self,
        device: &str,
        pane: &str,
        expected: &Context,
        id: String,
        actor: Option<String>,
        profile: String,
        check: bool,
    ) -> Result<serde_json::Value, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::AgentSwitch {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                expected: expected.clone(),
                id,
                actor,
                profile,
                check,
                reply,
            })
            .map_err(|_| "agent_unavailable".to_owned())?;
        result.recv().map_err(|_| "agent_unavailable".to_owned())?
    }

    /// `hide agent archive`, run on the owner thread.
    pub fn agent_archive(
        &self,
        device: &str,
        pane: &str,
        expected: &Context,
        id: String,
        actor: Option<String>,
    ) -> Result<serde_json::Value, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::AgentArchive {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                expected: expected.clone(),
                id,
                actor,
                reply,
            })
            .map_err(|_| "agent_unavailable".to_owned())?;
        result.recv().map_err(|_| "agent_unavailable".to_owned())?
    }

    /// `hide ps`, read on the owner thread.
    pub fn ps(&self, device: &str, pane: &str, all: bool) -> Result<serde_json::Value, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::Ps {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                all,
                reply,
            })
            .map_err(|_| "ps_unavailable".to_owned())?;
        result.recv().map_err(|_| "ps_unavailable".to_owned())?
    }

    /// One call on the automations (PRD automations B10): `hide automation`,
    /// a form's preview, or a phone's run and pause.
    pub fn automation(
        &self,
        call: hide_core::automations::Call,
    ) -> Result<serde_json::Value, String> {
        self.automation_from(call, None)
    }

    /// The automation screen's call, sent from `screen`: a focus it moves,
    /// such as giving the run's pane back, is chosen there, so one made in
    /// another machine's view counts only while that view shows.
    /// A call on Hide Bot's threads (`desk_thread_call`, `hide thread`),
    /// made from `surface` (the usage statistics' D-48).
    pub fn desk_thread_call(
        &self,
        call: hide_core::DeskThreadCall,
        surface: hide_core::product_analytics::ActiveSurface,
    ) -> Result<serde_json::Value, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::DeskThreadCall {
                call,
                surface,
                reply,
            })
            .map_err(|_| "desk_thread_unavailable".to_owned())?;
        // A taken message and a thread delete answer once their files are on
        // disk, waited here rather than on the owner thread (review round 1,
        // C1).
        result
            .recv()
            .map_err(|_| "desk_thread_unavailable".to_owned())??
            .settle()
    }

    /// The Hide Bot thread a Desk seat caller runs in, the window its
    /// conversation was last asked over with the hotkey (`hide app`'s
    /// default window) and the turn it runs.
    pub fn desk_caller_conversation(
        &self,
        caller: &str,
    ) -> Option<hide_core::DeskCallerConversation> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::DeskCallerConversation {
                caller: caller.to_owned(),
                reply,
            })
            .ok()?;
        result.recv().ok().flatten()
    }

    /// Hide's question for using the screen, on the caller's thread
    /// (`hide_core::Core::desk_thread_screen_ask`).
    pub fn desk_thread_screen_ask(
        &self,
        device: &str,
        caller: &str,
        (id, host): (&str, &str),
        ask: hide_core::ScreenAsk,
    ) -> Result<serde_json::Value, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::DeskScreenAsk {
                device: device.to_owned(),
                caller: caller.to_owned(),
                id: id.to_owned(),
                host: host.to_owned(),
                ask,
                reply,
            })
            .map_err(|_| "desk_thread_unavailable".to_owned())?;
        result
            .recv()
            .map_err(|_| "desk_thread_unavailable".to_owned())?
    }

    /// `hide thread list|read|ask|answer`, answered on the core's owner
    /// thread; an ask and an answer are judged by the caller that runs them.
    pub fn desk_thread_command(
        &self,
        device: &str,
        caller: &str,
        command: hide_core::DeskThreadCommand,
    ) -> Result<serde_json::Value, String> {
        // A bot at work here for a thread of another device calls in that
        // thread, whose core counts the call (PRD bot-other-device): it is
        // asked on this caller's thread, never the owner's.
        if matches!(command, hide_core::DeskThreadCommand::Call { .. }) {
            let (at, by, asked) = (device.to_owned(), caller.to_owned(), command.clone());
            if let Some(call) = self.on_owner(move |core| core.desk_asked_call(&at, &by, &asked))? {
                return call?.run();
            }
        }
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::DeskThread {
                device: device.to_owned(),
                caller: caller.to_owned(),
                command,
                reply,
            })
            .map_err(|_| "desk_thread_unavailable".to_owned())?;
        result
            .recv()
            .map_err(|_| "desk_thread_unavailable".to_owned())??
            .settle()
    }

    /// An outside connection's post or reply (`hide bot send|reply`),
    /// answered on the core's owner thread as the connection `caller` names.
    pub fn desk_thread_talk(
        &self,
        caller: &str,
        send: hide_core::DeskThreadSend,
    ) -> Result<serde_json::Value, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::DeskTalk {
                caller: caller.to_owned(),
                send,
                reply,
            })
            .map_err(|_| "desk_thread_unavailable".to_owned())?;
        result
            .recv()
            .map_err(|_| "desk_thread_unavailable".to_owned())??
            .settle()
    }

    pub fn automation_from(
        &self,
        call: hide_core::automations::Call,
        screen: Option<hide_core::LookScreen>,
    ) -> Result<serde_json::Value, String> {
        self.automation_with(call, screen, None)
    }

    /// A `hide automation` command's call from the pane capability `caller`.
    pub fn automation_by(
        &self,
        call: hide_core::automations::Call,
        caller: &str,
    ) -> Result<serde_json::Value, String> {
        self.automation_with(call, None, Some(caller.to_owned()))
    }

    fn automation_with(
        &self,
        call: hide_core::automations::Call,
        screen: Option<hide_core::LookScreen>,
        caller: Option<String>,
    ) -> Result<serde_json::Value, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::Automation {
                call,
                screen,
                caller,
                reply,
            })
            .map_err(|_| "automations_unavailable".to_owned())?;
        result
            .recv()
            .map_err(|_| "automations_unavailable".to_owned())?
    }

    /// What keeps the daemon with no screen: an automation that is on, or a
    /// bot at work.
    pub fn holds_idle(&self) -> Option<&'static str> {
        let mut holds = ["automation", "bot"].into_iter().zip(&self.idle_holds);
        holds
            .find(|(_, hold)| hold.load(std::sync::atomic::Ordering::SeqCst))
            .map(|(name, _)| name)
    }

    /// What the bots want of the relay and of the idle exit.
    pub fn bot_relay_demand(
        &self,
    ) -> tokio::sync::watch::Receiver<hide_core::access::BotRelayDemand> {
        self.bot_relay_demand.clone()
    }

    /// One call for an external tool (PRD hide-external-control): its
    /// request, status, leave, its key's proof or a command's check.
    pub fn access(&self, call: hide_core::access::Call) -> Result<serde_json::Value, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::Access { call, reply })
            .map_err(|_| "access_unavailable".to_owned())?;
        result.recv().map_err(|_| "access_unavailable".to_owned())?
    }

    /// `hide <path>` for a caller on `device`: started on the owner thread,
    /// then its receipt read again every `PROJECT_OPEN_POLL`, off the owner
    /// thread and the runtime lock, until it settles or `PROJECT_OPEN_WAIT`
    /// is over (`project_open_unconfirmed`). The same request id asked
    /// again joins its first receipt; `unheld` says whether a folder no
    /// registered checkout holds may be registered.
    pub fn project_open(
        &self,
        device: &str,
        path: &str,
        request_id: &str,
        unheld: hide_core::project_open::Unheld,
        caller: Option<&str>,
    ) -> Result<hide_core::project_open::ProjectOpenReceipt, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::ProjectOpen {
                device_id: device.to_owned(),
                path: path.to_owned(),
                request_id: request_id.to_owned(),
                unheld,
                caller: caller.map(str::to_owned),
                reply,
            })
            .map_err(|_| "project_open_unavailable".to_owned())?;
        result
            .recv()
            .map_err(|_| "project_open_unavailable".to_owned())??;
        self.project_receipt(request_id)
    }

    /// Registers this machine's folder `path` as a project and brings
    /// nothing forward, as a row of Add a project's importable list does
    /// (`create_workspace` with a request id), then waits for its receipt
    /// as [`Self::project_open`] does. The same request id asked again
    /// joins its first receipt.
    pub fn project_add(
        &self,
        path: &str,
        label: &str,
        request_id: &str,
    ) -> Result<hide_core::project_open::ProjectOpenReceipt, String> {
        let event = serde_json::json!({
            "schema_version": hide_core::SCHEMA_VERSION,
            "kind": "create_workspace",
            "payload": {
                "path": path, "label": label, "initialize_git": false,
                "request_id": request_id,
            },
        });
        self.dispatch(event.to_string().into_bytes())
            .map_err(|_| "project_open_unavailable".to_owned())?;
        self.project_receipt(request_id)
    }

    /// The receipt of the request `request_id` once it settles, read again
    /// every `PROJECT_OPEN_POLL` until `PROJECT_OPEN_WAIT` is over.
    #[allow(clippy::disallowed_methods)] // a production wait for the registration, bounded by PROJECT_OPEN_WAIT
    fn project_receipt(
        &self,
        request_id: &str,
    ) -> Result<hide_core::project_open::ProjectOpenReceipt, String> {
        use hide_core::project_open::ProjectOpenReceipt;
        let deadline = std::time::Instant::now() + PROJECT_OPEN_WAIT;
        loop {
            let (reply, result) = mpsc::channel();
            self.commands
                .send(Command::ProjectOpenReceipt {
                    request_id: request_id.to_owned(),
                    reply,
                })
                .map_err(|_| "project_open_unavailable".to_owned())?;
            match result
                .recv()
                .map_err(|_| "project_open_unavailable".to_owned())?
            {
                Some(ProjectOpenReceipt::Pending) => {}
                Some(receipt) => return Ok(receipt),
                // Displaced by 32 newer requests while it waited.
                None => return Err("project_open_unconfirmed".to_owned()),
            }
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return Err("project_open_unconfirmed".to_owned());
            }
            std::thread::sleep(PROJECT_OPEN_POLL.min(left));
        }
    }

    /// `hide device`, run on the owner thread; what only the named machine
    /// can answer is asked of it here, off that thread and the runtime lock.
    pub fn device_command(
        &self,
        device: &str,
        command: hide_core::device_command::DeviceCommand,
    ) -> Result<serde_json::Value, String> {
        let (reply, result) = mpsc::channel();
        self.commands
            .send(Command::Device {
                device_id: device.to_owned(),
                command,
                reply,
            })
            .map_err(|_| "device_unavailable".to_owned())?;
        match result
            .recv()
            .map_err(|_| "device_unavailable".to_owned())??
        {
            hide_core::core_calls::DeviceAnswer::Answer(value) => Ok(value),
            hide_core::core_calls::DeviceAnswer::Asked(ask) => ask.run(),
        }
    }

    pub fn set_file_roots(
        &self,
        roots: Vec<(std::path::PathBuf, std::fs::File)>,
    ) -> Result<(), String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::SetFileRoots { roots, reply })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped file-root reply".to_owned())?
    }

    /// Starts Desk with the identity and places hided gives its process.
    pub fn set_desk(&self, platform: Arc<dyn hide_core::desk::DeskPlatform>) -> Result<(), String> {
        let (reply, done) = mpsc::channel();
        self.commands
            .send(Command::SetDesk { platform, reply })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        done.recv()
            .map_err(|_| "core owner thread dropped the desk".to_owned())
    }

    /// Has the core offer this machine's Herdr save to move into its own
    /// engine (PRD engine-bundle-4-herdr-removal D-6 to D-8).
    pub fn set_herdr_import(
        &self,
        machine: Arc<dyn hide_core::herdr_import::Machine>,
    ) -> Result<(), String> {
        self.commands
            .send(Command::SetHerdrImport { machine })
            .map_err(|_| "core owner thread is gone".to_owned())
    }

    /// What the core offers for this machine's Herdr save now (B17).
    pub fn herdr_import_shown(&self) -> Result<Option<hide_core::HerdrImportSnapshot>, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::HerdrImportShown { reply })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped the Herdr import reply".to_owned())
    }

    /// This machine's panes run in the node's holders under the core's own
    /// engine. `panes` is where each device's node link sends its panes'
    /// proofs and command streams (`node_panes`).
    /// `install` is the installation this core is, decided at its start
    /// (`always_on::core_installation`): its panes name it and its node's
    /// kit installs from it.
    pub fn spawn(
        options: CoreOptions,
        panes: hide_node::ssh::PaneEventsSlot,
        peers: Option<Arc<dyn hide_node::ssh::host::peer::PeerDial>>,
        install: hide_host::kit::Installation,
    ) -> Result<Self, String> {
        let node = options.node_id.clone();
        let state_dir = std::path::Path::new(&options.app_state_path)
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .to_path_buf();
        let definitions_home = core_home(&options)?;
        let (command_tx, command_rx) = mpsc::channel::<Command>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let (notify_tx, _) = broadcast::channel(32);
        let notify_for_thread = notify_tx.clone();
        let (reports, terminal_reports) = hide_core::terminal_reports::terminal_reports();
        let reports: Arc<dyn ReportSink> = Arc::new(reports);
        let hub = TerminalHub::new();
        let outputs = crate::relay::ScreenOutputs::new(Arc::clone(&hub));
        let LocalTerminals {
            service: local,
            holders,
        } = local_terminals(
            &options,
            Arc::clone(&outputs) as Arc<dyn OutputSink>,
            Arc::clone(&reports),
        )?;
        let pane_holders = holders.clone();
        // A holder that died without saying why is settled by a start of the
        // daemon, which this one asks for (`holder_restart`).
        holders.on_holder_lost(crate::holder_restart::on_holder_lost(state_dir.clone()));
        // One node answers for this machine, to the core and to its engine
        // alike, so the core's stop closes the one that owns the panes.
        let records_install = install.id().map(str::to_owned);
        let own_node = Arc::new(own_node(&options, &state_dir, holders, &local, install)?);
        let engine = local_engine(&options, &state_dir, Arc::clone(&own_node), records_install)?;
        let terminals = Arc::new(Router::new(
            Arc::clone(&local) as Arc<dyn hide_node_link::terminal::TerminalNode>,
            Arc::clone(&outputs) as Arc<dyn OutputSink>,
            reports,
        ));
        let routes = Arc::clone(&terminals);
        let core_engine = engine.clone();
        let thread = thread::Builder::new()
            .name("hided-core".into())
            .spawn(move || {
                owner_loop(
                    options,
                    (own_node, core_engine),
                    (panes, peers),
                    (routes, terminal_reports),
                    command_rx,
                    ready_tx,
                    notify_for_thread,
                )
            })
            .map_err(|error| format!("core owner thread failed to start: {error}"))?;
        ready_rx
            .recv()
            .map_err(|_| "core owner thread exited before ready".to_owned())??;
        let idle_holds = {
            let (reply, rx) = mpsc::channel();
            command_tx
                .send(Command::IdleHolds { reply })
                .map_err(|_| "core owner thread is gone".to_owned())?;
            rx.recv()
                .map_err(|_| "core owner thread dropped what holds the idle exit".to_owned())?
        };
        let bot_relay_demand = {
            let (reply, rx) = mpsc::channel();
            command_tx
                .send(Command::BotRelayDemand { reply })
                .map_err(|_| "core owner thread is gone".to_owned())?;
            rx.recv()
                .map_err(|_| "core owner thread dropped the bot relay demand channel".to_owned())?
        };
        let handle = Self {
            node,
            commands: command_tx,
            notify: notify_tx,
            terminals,
            hub,
            outputs,
            state_dir,
            definitions_home,
            engine,
            holders: pane_holders,
            running: Mutex::new(Some(Running { thread, local })),
            idle_holds,
            bot_relay_demand,
        };
        handle.read_agent_definitions();
        Ok(handle)
    }

    /// The core's input gate (`hide_core::input_gate`), which a writer that
    /// does not go through a node's terminal asks at the write.
    pub fn input_gate(&self) -> Result<Arc<hide_core::input_gate::PaneInputGate>, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::InputGate { reply })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped the input gate reply".to_owned())
    }

    /// Dispatches an event that is no screen's choice: the daemon's own, or
    /// a client's that moves no part of the operator's look.
    pub fn dispatch(&self, event: Vec<u8>) -> Result<(), String> {
        self.dispatch_from(event, None)
    }

    /// The thread's input completion goes to its caller even when snapshots
    /// coalesce. The same core input worker performs the write.
    pub fn send_thread_input(
        &self,
        kind: String,
        payload: serde_json::Value,
        reply: impl Fn(Result<hide_core::ThreadInputState, &'static str>) + Send + Sync + 'static,
    ) -> Result<(), String> {
        self.on_owner(move |core| core.send_thread_input(&kind, payload, reply))
    }

    /// Dispatches a client's event sent from `screen`: whatever it chooses
    /// of the operator's look is chosen there, so a choice made in another
    /// machine's view counts only while that machine shows it; with none (a
    /// tool's), what it moves stays where the operator last chose
    /// (`event_class::Client::look_screen`).
    pub fn dispatch_from(
        &self,
        event: Vec<u8>,
        screen: Option<hide_core::LookScreen>,
    ) -> Result<(), String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::Dispatch {
                event,
                screen,
                reply,
            })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped dispatch reply".to_owned())?
    }

    /// The link to the node `device_id` names; see `Core::node_link`.
    pub fn node_link(&self, device_id: &str) -> Result<Arc<dyn NodeLink>, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::DeviceChannel {
                device_id: device_id.to_owned(),
                reply,
            })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped device-channel reply".to_owned())?
    }

    /// The paths of the projects registered on `device_id`; see
    /// `Core::registered_paths`.
    pub fn registered_paths(&self, device_id: &str) -> Result<Vec<String>, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::RegisteredPaths {
                device_id: device_id.to_owned(),
                reply,
            })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped registered-paths reply".to_owned())
    }

    /// The files Desk still has to send; see `Core::desk_files_in_use`.
    pub fn desk_files_in_use(&self) -> Result<Vec<String>, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::DeskFilesInUse { reply })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped desk-files reply".to_owned())
    }

    /// Holds the files of a send the core refused after they were
    /// committed; see `Core::desk_hold_files`. Answered once held, so the
    /// window's next call finds them.
    pub fn desk_hold_files(&self, files: Vec<hide_core::DeskAttachment>) -> Result<(), String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::DeskHoldFiles { files, reply })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped desk-hold reply".to_owned())
    }

    /// The files the operator's waiting words name; see
    /// `Core::input_files_in_use`.
    pub fn input_files_in_use(&self) -> Result<Vec<String>, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::InputFilesInUse { reply })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped input-files reply".to_owned())
    }

    /// Whether words to `pane_id` wait now; see `Core::input_waits`.
    pub fn input_waits(&self, pane_id: &str) -> Result<bool, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::InputWaits {
                pane_id: pane_id.to_owned(),
                reply,
            })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped input-waits reply".to_owned())
    }

    /// `pane_id`'s waiting words; see `Core::input_queue`.
    pub fn input_queue(&self, pane_id: &str) -> Result<Option<serde_json::Value>, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::InputQueue {
                pane_id: pane_id.to_owned(),
                reply,
            })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped input-queue reply".to_owned())
    }

    /// The words `pane_id`'s terminal input holds; see `Core::leftover`.
    pub fn leftover(&self, pane_id: &str) -> Result<Option<serde_json::Value>, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::Leftover {
                pane_id: pane_id.to_owned(),
                reply,
            })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped leftover reply".to_owned())
    }

    /// The agent kind whose terminal input a write to `pane_id` reads
    /// first; see `Core::composer_kind`.
    pub fn composer_kind(&self, pane_id: &str) -> Result<String, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::ComposerKind {
                pane_id: pane_id.to_owned(),
                reply,
            })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped composer-kind reply".to_owned())
    }

    /// Holds words in `pane_id`'s line; see `Core::queue_input`.
    pub fn queue_input(
        &self,
        pane_id: &str,
        text: String,
        paths: Vec<String>,
        bytes: u64,
        stage_id: String,
    ) -> Result<u64, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::QueueInput {
                pane_id: pane_id.to_owned(),
                text,
                paths,
                bytes,
                stage_id,
                reply,
            })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped queue-input reply".to_owned())?
    }

    /// A step of ■ in `pane_id`; see `Core::interrupt`.
    pub fn interrupt(
        &self,
        pane_id: &str,
        step: hide_core::InterruptStep,
    ) -> Result<Vec<String>, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::Interrupt {
                pane_id: pane_id.to_owned(),
                step,
                reply,
            })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped interrupt reply".to_owned())?
    }

    pub fn workspace_remote_routes(&self) -> Result<Vec<hide_core::WorkspaceRemoteRoute>, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::WorkspaceRemoteRoutes { reply })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped remote routes".to_owned())
    }

    /// This machine's engine.
    pub fn engine(&self) -> &EngineHandle {
        &self.engine
    }

    /// This machine's pane holders, which the core's own engine runs.
    pub fn pane_holders(&self) -> &Arc<Holders> {
        &self.holders
    }

    /// The Views of what Hide Bot thread `thread`'s sessions made that are
    /// open now; see `Core::thread_looks`.
    pub fn thread_looks(&self, thread: u64) -> Result<Option<hide_core::LookViews>, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::ThreadLooks { thread, reply })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped the looks reply".to_owned())?
    }

    /// The Views the agent in `pane_id` has open; see `Core::agent_looks`.
    pub fn agent_looks(&self, pane_id: &str) -> Result<Option<hide_core::LookViews>, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::AgentLooks {
                pane_id: pane_id.to_owned(),
                reply,
            })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped the looks reply".to_owned())?
    }

    /// Where the conversation of the agent in this machine's pane `pane_id`
    /// is read; see `Core::pane_conversation`. `None` while no row shows an
    /// agent there, or when the owner thread is gone.
    pub fn pane_conversation(&self, pane_id: &str) -> Option<hide_core::PaneConversation> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::PaneConversation {
                pane_id: pane_id.to_owned(),
                reply,
            })
            .ok()?;
        rx.recv().ok().flatten()
    }

    /// Where the sessions a page of a thread names run, and the page's
    /// parts with each reply the core could address; see
    /// `Core::thread_sessions`. The parts as given and no sessions when the
    /// owner thread is gone.
    pub fn thread_sessions(
        &self,
        session: String,
        updates: Vec<serde_json::Value>,
        parts: std::collections::BTreeMap<String, hide_session::thread::HideCall>,
    ) -> ThreadPlaces {
        let (reply, rx) = mpsc::channel();
        if let Err(mpsc::SendError(Command::ThreadSessions { parts, .. })) =
            self.commands.send(Command::ThreadSessions {
                session,
                updates,
                parts,
                reply,
            })
        {
            return (parts, std::collections::BTreeMap::new());
        }
        rx.recv().unwrap_or_default()
    }

    /// The prepared change-list read of a checkout; see
    /// `Core::prepare_checkout_changes`.
    pub fn prepare_checkout_changes(
        &self,
        device_id: &str,
        checkout_path: &str,
        committed: bool,
    ) -> Result<hide_core::PreparedChanges, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::CheckoutChanges {
                device_id: device_id.to_owned(),
                checkout_path: checkout_path.to_owned(),
                committed,
                reply,
            })
            .map_err(|_| "core_unavailable".to_owned())?;
        rx.recv().map_err(|_| "core_unavailable".to_owned())?
    }

    /// The prepared read of one changed file of a pull request; see
    /// `Core::prepare_pr_file`.
    pub fn prepare_pr_file(
        &self,
        workspace_id: String,
        number: u32,
        head: String,
        path: String,
    ) -> Result<hide_core::PreparedPrFile, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::PrFile {
                workspace_id,
                number,
                head,
                path,
                reply,
            })
            .map_err(|_| "core_unavailable".to_owned())?;
        rx.recv().map_err(|_| "core_unavailable".to_owned())?
    }

    /// Who answers a call proved only by the folder it was made in; see
    /// `Core::folder_call`. A core that does not answer leaves the call
    /// where it was: with this machine.
    pub fn folder_call(&self, folder: &str) -> hide_core::guest_panes::FolderCall {
        let (reply, rx) = mpsc::channel();
        if self
            .commands
            .send(Command::FolderCall {
                folder: folder.to_owned(),
                reply,
            })
            .is_err()
        {
            return hide_core::guest_panes::FolderCall::Host;
        }
        rx.recv()
            .unwrap_or(hide_core::guest_panes::FolderCall::Host)
    }

    /// The engine the core holds for a connected SSH device; see
    /// `Core::device_engine`.
    pub fn device_engine(&self, device_id: &str) -> Result<Option<EngineHandle>, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::DeviceEngine {
                device_id: device_id.to_owned(),
                reply,
            })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped the device connection reply".to_owned())
    }

    /// Where the files a phone's reply attaches go for a pane of
    /// `device_id`; see `Core::input_attach`.
    pub fn input_attach(
        &self,
        device_id: &str,
    ) -> Result<hide_core::operator_input::Attach, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::InputAttach {
                device_id: device_id.to_owned(),
                reply,
            })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped the attach reply".to_owned())?
            .ok_or_else(|| "core refused the attach off its owner thread".to_owned())
    }

    /// What `device`'s switch to its machine's own connection starts from;
    /// see `Core::device_switch_source`.
    pub fn device_switch_source(
        &self,
        device: &str,
    ) -> Result<hide_core::DeviceSwitchSource, &'static str> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::DeviceSwitchSource {
                device: device.to_owned(),
                reply,
            })
            .map_err(|_| "hide_unavailable")?;
        rx.recv().map_err(|_| "hide_unavailable")?
    }

    /// Whether `device` took the connection of the machine under `key`,
    /// `None` while its switch is under way; see
    /// `Core::device_switch_landed`. A core that does not answer has not
    /// switched it.
    pub fn device_switch_landed(&self, device: &str, key: &str) -> Option<bool> {
        let (reply, rx) = mpsc::channel();
        let asked = self.commands.send(Command::DeviceSwitchLanded {
            device: device.to_owned(),
            key: key.to_owned(),
            reply,
        });
        match asked {
            Ok(()) => rx.recv().unwrap_or(Some(false)),
            Err(_) => Some(false),
        }
    }

    /// How many terminals of this machine's `device` lists; see
    /// `Core::device_terminals`. A core that does not answer did not read
    /// them.
    pub fn device_terminals(&self, device: &str) -> Option<usize> {
        let (reply, rx) = mpsc::channel();
        let asked = self.commands.send(Command::DeviceTerminals {
            device: device.to_owned(),
            reply,
        });
        asked.ok().and_then(|()| rx.recv().ok().flatten())
    }

    /// Why a node dialing this core would be refused, before its link is
    /// started (PRD core-host-node-remote-core D-10).
    pub fn inbound_refusal(&self, node: &str) -> Option<String> {
        let (reply, rx) = mpsc::channel();
        if self
            .commands
            .send(Command::InboundRefusal {
                node: node.to_owned(),
                reply,
            })
            .is_err()
        {
            return Some("core_unavailable".to_owned());
        }
        rx.recv()
            .unwrap_or_else(|_| Some("core_unavailable".to_owned()))
    }

    /// Hands the core the link of a node that dialed it. A refusal drops
    /// the arrived node, whose transport closes the link.
    pub fn accept_inbound_node(
        &self,
        node: &str,
        label: &str,
        arrived: hide_core::remote::Arrived,
    ) -> Result<(), String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::InboundNode {
                node: node.to_owned(),
                label: label.to_owned(),
                arrived,
                reply,
            })
            .map_err(|_| "core_unavailable".to_owned())?;
        rx.recv().map_err(|_| "core_unavailable".to_owned())?
    }

    pub fn browser_route_source(
        &self,
        device_id: &str,
        checkout_path: &str,
        view_id: &str,
        load: u64,
    ) -> Result<Option<hide_core::workspace_control::BrowserRouteSource>, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::BrowserRouteSource {
                device_id: device_id.to_owned(),
                checkout_path: checkout_path.to_owned(),
                view_id: view_id.to_owned(),
                load,
                reply,
            })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped browser route source".to_owned())
    }

    /// The grants of the outside files whose View is open now, each with
    /// whether an agent opened it (`outside_files.rs`); none once the owner
    /// thread is gone.
    pub fn outside_grants(&self) -> std::collections::HashMap<String, bool> {
        let (reply, rx) = mpsc::channel();
        let _ = self.commands.send(Command::OutsideGrants { reply });
        rx.recv().unwrap_or_default()
    }

    /// What a hook's Memory read for the pane in `context` is answered from,
    /// as the core knows it now; the node call and the store read run on the
    /// caller's blocking task. The owner's answer is waited for until the
    /// hook's `deadline` at most, the one its node call and store read share.
    /// What a hook's answer is read from, in one trip to the owner thread:
    /// Memory's scope for the hook in `pane`, at a prompt the session's open
    /// questions' (`asks` names the pane and the session the hook names) and
    /// at a session start the Project's other sessions' (`brief`, the same
    /// pair).
    pub fn hook_scope(
        &self,
        context: &Context,
        pane: &str,
        asks: Option<(String, String)>,
        brief: Option<(String, String)>,
        deadline: std::time::Instant,
    ) -> HookScope {
        let (reply, rx) = mpsc::channel();
        let failed = |reason| {
            (
                MemoryScopes {
                    project: Err(reason),
                    bot: None,
                },
                None,
                None,
            )
        };
        if self
            .commands
            .send(Command::MemoryScope {
                context: context.clone(),
                pane: pane.to_owned(),
                asks,
                brief,
                reply,
            })
            .is_err()
        {
            return failed("core_unavailable");
        }
        match rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
            Ok(scope) => scope,
            Err(mpsc::RecvTimeoutError::Timeout) => failed("core_deadline"),
            Err(mpsc::RecvTimeoutError::Disconnected) => failed("core_unavailable"),
        }
    }

    /// `hide session fold-ask`: the caller's own session and the link worker,
    /// named on the owner thread; the fold runs on the caller's task.
    pub fn fold_ask_scope(
        &self,
        device: &str,
        pane: &str,
        expected: &Context,
        id: &str,
    ) -> Result<hide_core::links::agent_asks::FoldScope, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::FoldAsk {
                device_id: device.to_owned(),
                pane_id: pane.to_owned(),
                expected: expected.clone(),
                id: id.to_owned(),
                reply,
            })
            .map_err(|_| "ask_unavailable".to_owned())?;
        rx.recv().map_err(|_| "ask_unavailable".to_owned())?
    }

    /// What a `hide session` command reads, as the core knows it now; the
    /// read itself runs on the caller's blocking task.
    pub fn session_scope(
        &self,
        context: &Context,
    ) -> Option<hide_core::links::session_command::SessionScope> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::Session(SessionAsk::Scope {
                context: context.clone(),
                reply,
            }))
            .ok()?;
        rx.recv().ok().flatten()
    }

    /// The Projects a `hide links` read may answer from, as the core knows
    /// them now; the read itself runs on the caller's blocking task.
    pub fn links_scope(&self, context: &Context) -> Option<hide_core::links::query::Scope> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::LinksScope {
                context: context.clone(),
                reply,
            })
            .ok()?;
        rx.recv().ok().flatten()
    }

    /// Whether a Desk seat's process on `device_id` still holds `grant`;
    /// false when the core is gone.
    pub fn desk_grant_live(&self, device_id: &str, grant: u64) -> bool {
        let (reply, rx) = mpsc::channel();
        if self
            .commands
            .send(Command::DeskGrantLive {
                device_id: device_id.to_owned(),
                grant,
                reply,
            })
            .is_err()
        {
            return false;
        }
        rx.recv().unwrap_or(false)
    }

    pub fn workspace_query(
        &self,
        device_id: &str,
        pane_id: &str,
        query: Query,
    ) -> Result<QueryResult, Refusal> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::WorkspaceQuery {
                device_id: device_id.to_owned(),
                pane_id: pane_id.to_owned(),
                query,
                reply,
            })
            .map_err(|_| Refusal {
                reason: "core_unavailable",
                next_action: "Reconnect Hide and retry",
            })?;
        rx.recv().map_err(|_| Refusal {
            reason: "core_unavailable",
            next_action: "Reconnect Hide and retry",
        })?
    }

    pub fn workspace_action(
        &self,
        device_id: &str,
        pane_id: &str,
        expected: &Context,
        request_id: &str,
        action: Action,
        material: Result<Option<ActionMaterial>, Refusal>,
    ) -> Result<ActionResult, Refusal> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::WorkspaceAction {
                device_id: device_id.to_owned(),
                pane_id: pane_id.to_owned(),
                expected: expected.clone(),
                request_id: request_id.to_owned(),
                action,
                material: Box::new(material),
                reply,
            })
            .map_err(|_| Refusal {
                reason: "core_unavailable",
                next_action: "Reconnect Hide and retry",
            })?;
        rx.recv().map_err(|_| Refusal {
            reason: "core_unavailable",
            next_action: "Reconnect Hide and retry",
        })?
    }

    pub fn workspace_prepare_action(
        &self,
        device_id: &str,
        pane_id: &str,
        expected: &Context,
        request_id: &str,
        action: &Action,
    ) -> Result<ActionPreparation, Refusal> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::WorkspacePrepare {
                device_id: device_id.to_owned(),
                pane_id: pane_id.to_owned(),
                expected: expected.clone(),
                request_id: request_id.to_owned(),
                action: action.clone(),
                reply,
            })
            .map_err(|_| Refusal {
                reason: "core_unavailable",
                next_action: "Reconnect Hide and retry",
            })?;
        rx.recv().map_err(|_| Refusal {
            reason: "core_unavailable",
            next_action: "Reconnect Hide and retry",
        })?
    }

    pub fn snapshot(&self, have_revision: u64) -> Result<SnapshotReply, String> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::Snapshot {
                have_revision,
                reply,
            })
            .map_err(|_| "core owner thread is gone".to_owned())?;
        rx.recv()
            .map_err(|_| "core owner thread dropped snapshot reply".to_owned())?
    }

    /// Ends the core once: the first call takes what it ends, so `Drop`
    /// after an explicit shutdown closes nothing again and never waits out
    /// a timed-out close a second time. A second caller waits under the lock
    /// until the first has finished.
    pub fn shutdown(&self) {
        let mut running = self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(Running { thread, local }) = running.take() else {
            return;
        };
        let _ = self.commands.send(Command::Shutdown);
        let _ = thread.join();
        // The core that installs devices is gone: a device's terminals end,
        // and so do this machine's sessions and their attach children, now
        // rather than when the last holder of the router lets it go.
        self.terminals.remove_every_device();
        local.close();
    }
}

impl Drop for CoreHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// This machine's node: it answers for the core's home, keeps what it
/// measured of each repository's worktrees and the View feedback in the
/// state folder, installs the kit from the parts beside this program, and
/// answers the core's own engine from the node's pane holders (PRD
/// engine-bundle-3-core-owns D-5).
fn own_node(
    options: &CoreOptions,
    state_dir: &std::path::Path,
    holders: Arc<Holders>,
    service: &Arc<Service>,
    install: hide_host::kit::Installation,
) -> Result<hide_node::Local, String> {
    let home = core_home(options)?;
    // A start's prompt file left by a line that never ran, from before this
    // daemon started, is finished.
    hide_host::prompt_files::sweep(Some(state_dir));
    // The install kit's parts ship beside this binary: in the app bundle, or
    // in the build folder a login item, a core update or a move before 1.2.0
    // placed in one of this account's install roots, which the login item's
    // core runs on a machine that may have no app; a login item's copy of
    // the app's build installs the app's kit, from the package it stands in
    // for. A daemon anywhere else, a development build among them, installs
    // nothing (PRD device-parity D-19). The start decided it once, with the
    // installation the panes name (`always_on::core_installation`).
    let node = hide_node::Local::new(Some(home.clone()))
        // What the node measured of each repository's worktrees outlives
        // the daemon, in the core's state folder.
        .keeping_worktree_facts_in(hide_kit::layout::worktree_facts(state_dir))
        .keeping_feedback_in(state_dir.to_path_buf())
        .with_panes(Arc::new(LocalPanes::for_account(
            holders,
            Arc::clone(service),
            home.clone(),
            install.panes.clone(),
        )))
        .with_install(install);
    Ok(node)
}

/// The engine that runs this machine's panes: the core's own engine over
/// `node`'s pane holders, standing for this state folder's engine folder
/// (PRD engine-bundle-3-core-owns D-5). `install` is the installation whose
/// panes this daemon starts, which its hooks' records folder is composed
/// with.
fn local_engine(
    options: &CoreOptions,
    state_dir: &std::path::Path,
    node: Arc<hide_node::Local>,
    install: Option<String>,
) -> Result<EngineHandle, String> {
    let home = core_home(options)?;
    // The operator's agents are known as the engine opens, so the restore
    // that starts with it resumes theirs too; a folder that cannot be read
    // leaves the built-in ones, and the core's read logs why.
    let definitions = hide_kit::agent_definitions::read(&home)
        .unwrap_or_else(|_| hide_agent_adapter::definition::Catalog::read(Vec::new()));
    EngineHandle::own(node, state_dir.to_path_buf(), home, definitions, install)
}

/// This machine's terminal service over the pane holders, over the state
/// folder's records, the holder beside this program, and on Windows the
/// pinned ConPTY runtime beside it (`Holders::start_local`, which the node's
/// measuring tools start too).
fn local_terminals(
    options: &CoreOptions,
    outputs: Arc<dyn OutputSink>,
    reports: Arc<dyn ReportSink>,
) -> Result<LocalTerminals, String> {
    use hide_node::terminal::holder::HolderFolders;
    let state_dir = std::path::Path::new(&options.app_state_path)
        .parent()
        .ok_or("the app state path has no folder")?
        .to_path_buf();
    let home = core_home(options)?;
    Holders::start_local(
        HolderFolders {
            home: &home,
            state_dir: &state_dir,
        },
        outputs,
        reports,
    )
}

/// The account home the core works for: the one the options name, else
/// the process's.
fn core_home(options: &CoreOptions) -> Result<std::path::PathBuf, String> {
    match options.home.as_ref() {
        Some(home) => Ok(std::path::PathBuf::from(home)),
        None => hide_platform::host::home_dir()
            .map_err(|error| format!("pane holders need a home folder: {error}")),
    }
}

fn owner_loop(
    options: CoreOptions,
    (own_node, own_engine): (Arc<hide_node::Local>, EngineHandle),
    (panes, peers): (
        hide_node::ssh::PaneEventsSlot,
        Option<Arc<dyn hide_node::ssh::host::peer::PeerDial>>,
    ),
    (terminals, terminal_reports): (Arc<Router>, hide_core::terminal_reports::TerminalReports),
    commands: Receiver<Command>,
    ready: Sender<Result<(), String>>,
    notify: broadcast::Sender<()>,
) {
    // The home the core reads and writes for: the configured one, else the
    // process's, as the core decides.
    let home = options
        .home
        .as_ref()
        .map(std::path::PathBuf::from)
        .or_else(|| hide_platform::host::home_dir().ok());
    let state_dir = std::path::Path::new(&options.app_state_path)
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .to_path_buf();
    // The program builds devices run, and the `hide` that answers ssh's
    // sign-in questions, ship beside this binary; a daemon anywhere else
    // carries none, which leaves each device's node `unsupported` with that
    // reason.
    let device_home = match crate::env::device_home() {
        Ok(home) => home,
        Err(reason) => {
            let _ = ready.send(Err(reason));
            return;
        }
    };
    let devices = hide_node::ssh::Connector::new(
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf)),
        // A device of another platform gets this build's own release's kit.
        crate::cli::RELEASE,
    )
    .with_pane_events(panes)
    .with_terminals(Arc::clone(&terminals) as Arc<dyn DeviceSink>)
    // Every device's panes run on the core's own engine too, in pane
    // holders the device's node runs (PRD
    // engine-bundle-3-core-owns D-22).
    .with_device_home(device_home);
    // Machines paired with this one are devices too (PRD
    // device-connect-iroh D-61), reached on the connection the daemon keeps.
    let devices = match peers {
        Some(dial) => devices.with_peers(dial),
        None => devices,
    };
    // This PC's WSL distributions are devices too (PRD wsl-device D-01);
    // there is no WSL to reach on any other system.
    let devices = match hide_node::ssh::host::wsl::WslAccess::of_this_pc() {
        Some(wsl) => devices.with_wsl(wsl),
        None => devices,
    };
    let analytics = crate::env::product_analytics_token().and_then(|token| {
        match crate::product_analytics::Worker::start(
            &crate::cli::RELEASE,
            home.as_deref(),
            &state_dir,
            token,
        ) {
            Ok(worker) => worker,
            Err(reason) => {
                hide_core::diagnostic!(
                    serde_json::json!({ "component": "product_analytics", "kind": reason })
                );
                None
            }
        }
    });
    let Some(core) = Core::create_with_product_analytics(
        options,
        own_node,
        Some(own_engine),
        std::sync::Arc::new(devices),
        terminals,
        terminal_reports,
        analytics.as_ref().map(|worker| {
            Arc::clone(&worker.client) as Arc<dyn hide_core::product_analytics::Sink>
        }),
    ) else {
        let _ = ready.send(Err(
            "hide-core create failed (check schema_version and paths)".to_owned(),
        ));
        return;
    };
    core.on_change(move || {
        let _ = notify.send(());
    });
    let _ = ready.send(Ok(()));
    // A command that panics is given up alone: its caller hears that no reply
    // came, and the next command is taken at once (ADR 0006, A panic in the
    // daemon).
    let mut held_roots = hide_node::HeldRoots::default();
    while hide_core::recover::caught(|| {
        serve(&core, &commands, analytics.as_ref(), &mut held_roots);
    })
    .is_err()
    {}
    core.clear_on_change();
}

/// Answers the commands until the daemon's stop, or until every sender is gone.
fn serve(
    core: &Core,
    commands: &Receiver<Command>,
    analytics: Option<&crate::product_analytics::Worker>,
    held_roots: &mut hide_node::HeldRoots,
) {
    while let Ok(command) = commands.recv() {
        match command {
            Command::DeliveryHuman { reply } => {
                let _ = reply.send(core.prepare_delivery_human());
            }
            Command::OnOwner(ask) => ask(core),
            Command::ProductEvent(event) => {
                if let Some(worker) = analytics {
                    hide_core::product_analytics::Sink::capture(&*worker.client, event);
                }
            }
            Command::PhoneActive(road) => core.note_phone_active(road),
            Command::FeatureUsed(feature) => core.note_feature_used(feature),
            Command::MemoryPrepare {
                device_id,
                pane_id,
                expected,
                command,
                reply,
            } => {
                let _ = reply.send(core.prepare_memory(&device_id, &pane_id, &expected, command));
            }
            Command::PanePrepare {
                device_id,
                pane_id,
                expected,
                command,
                reply,
            } => {
                let _ =
                    reply.send(core.prepare_pane_command(&device_id, &pane_id, &expected, command));
            }
            Command::WorktreeRemove {
                device_id,
                pane_id,
                expected,
                command,
                waited,
                reply,
            } => {
                let _ = reply.send(core.worktree_remove(
                    &device_id,
                    &pane_id,
                    &expected,
                    &command,
                    waited.as_ref(),
                ));
            }
            Command::WorktreeRemovalAnswer { id, reply } => {
                let _ = reply.send(core.worktree_removal_answer(id));
            }
            Command::WorktreesReadLanded { read, reply } => {
                let _ = reply.send(core.worktrees_read_landed(&read));
            }
            Command::Mission {
                device_id,
                pane_id,
                expected,
                command,
                reply,
            } => {
                let _ = reply.send(core.mission_command(&device_id, &pane_id, &expected, command));
            }
            Command::Plan {
                device_id,
                pane_id,
                expected,
                command,
                proofs,
                reply,
            } => {
                let _ = reply
                    .send(core.plan_command(&device_id, &pane_id, &expected, command, &proofs));
            }
            Command::Todo {
                device_id,
                pane_id,
                context,
                request_id,
                command,
                reply,
            } => {
                let _ = reply
                    .send(core.todo_command(&device_id, &pane_id, &context, request_id, command));
            }
            Command::PlanContext {
                device_id,
                pane_id,
                reply,
            } => {
                let _ = reply.send(core.plan_context(&device_id, &pane_id));
            }
            Command::HookStatus {
                device_id,
                pane_id,
                report,
                lineage,
                reply,
            } => {
                let _ =
                    reply.send(core.hook_status(&device_id, &pane_id, &report, lineage.as_deref()));
            }
            Command::AgentExec {
                device_id,
                pane_id,
                report,
                reply,
            } => {
                let _ = reply.send(core.agent_exec(&device_id, &pane_id, report));
            }
            Command::ExecStart {
                device_id,
                pane_id,
                attempt,
                reply,
            } => {
                let _ = reply.send(core.prepare_exec_start(&device_id, &pane_id, &attempt));
            }
            Command::AgentDefinitions { home, read } => core.set_agent_definitions(home, read),
            Command::AgentProfile {
                device_id,
                command,
                reply,
            } => {
                let _ = reply.send(core.prepare_agent_profile(&device_id, command));
            }
            Command::Store {
                device_id,
                pane_id,
                command,
                reply,
            } => {
                let _ = reply.send(core.prepare_store(&device_id, &pane_id, command));
            }
            Command::AgentCatalog {
                device_id,
                machine,
                timed_out,
                reply,
            } => {
                let _ = reply.send(core.agent_catalog(&device_id, machine.as_deref(), timed_out));
            }
            Command::Ps {
                device_id,
                pane_id,
                all,
                reply,
            } => {
                let _ = reply.send(core.ps(&device_id, &pane_id, all));
            }
            Command::Access { call, reply } => {
                let _ = reply.send(core.access(call));
            }
            Command::DeskThreadCall {
                call,
                surface,
                reply,
            } => {
                let _ = reply.send(core.desk_thread_call(call, surface));
            }
            Command::DeskThread {
                device,
                caller,
                command,
                reply,
            } => {
                let _ = reply.send(match command {
                    hide_core::DeskThreadCommand::Open { .. }
                    | hide_core::DeskThreadCommand::Call { .. }
                    | hide_core::DeskThreadCommand::Stop { .. } => core
                        .desk_delegate(&device, &caller, &command)
                        .map(hide_core::DeskThreadAnswer::ready),
                    hide_core::DeskThreadCommand::Ask { .. } => core
                        .desk_thread_ask(&device, &caller, &command)
                        .map(hide_core::DeskThreadAnswer::ready),
                    hide_core::DeskThreadCommand::Answer { thread, item, said } => core
                        .desk_thread_answer(&device, &caller, (thread, item, said))
                        .map(hide_core::DeskThreadAnswer::ready),
                    _ => core.desk_thread_command(&device, &caller, &command),
                });
            }
            Command::DeskTalk {
                caller,
                send,
                reply,
            } => {
                let _ = reply.send(core.desk_thread_talk(&caller, send));
            }
            Command::DeskCallerConversation { caller, reply } => {
                let _ = reply.send(core.desk_caller_conversation(&caller));
            }
            Command::DeskScreenAsk {
                device,
                caller,
                id,
                host,
                ask,
                reply,
            } => {
                let _ =
                    reply.send(core.desk_thread_screen_ask(&device, &caller, (&id, &host), &ask));
            }
            Command::Automation {
                call,
                screen,
                caller,
                reply,
            } => {
                let _ = reply.send(core.automation_with(call, screen, caller.as_deref()));
            }
            Command::IdleHolds { reply } => {
                let _ = reply.send([core.automations_on(), core.bots_at_work()]);
            }
            Command::BotRelayDemand { reply } => {
                let _ = reply.send(core.bot_relay_demand());
            }
            Command::AgentSleep {
                device_id,
                pane_id,
                expected,
                id,
                actor,
                reply,
            } => {
                let _ = reply.send(core.agent_sleep(
                    &device_id,
                    &pane_id,
                    &expected,
                    &id,
                    actor.as_deref(),
                ));
            }

            Command::AgentSwitch {
                device_id,
                pane_id,
                expected,
                id,
                actor,
                profile,
                check,
                reply,
            } => {
                let _ = reply.send(core.agent_switch(
                    &device_id,
                    &pane_id,
                    &expected,
                    &id,
                    actor.as_deref(),
                    &profile,
                    check,
                ));
            }

            Command::AgentArchive {
                device_id,
                pane_id,
                expected,
                id,
                actor,
                reply,
            } => {
                let _ = reply.send(core.agent_archive(
                    &device_id,
                    &pane_id,
                    &expected,
                    &id,
                    actor.as_deref(),
                ));
            }

            Command::Device {
                device_id,
                command,
                reply,
            } => {
                let _ = reply.send(core.device_command(&device_id, command));
            }

            Command::ProjectOpen {
                device_id,
                path,
                request_id,
                unheld,
                caller,
                reply,
            } => {
                let _ = reply.send(core.project_open(
                    &device_id,
                    &path,
                    &request_id,
                    unheld,
                    caller.as_deref(),
                ));
            }

            Command::ProjectOpenReceipt { request_id, reply } => {
                let _ = reply.send(core.project_open_receipt(&request_id));
            }

            Command::KeptLetterPrepare {
                device_id,
                pane_id,
                terminal_id,
                command,
                reply,
            } => {
                let _ = reply.send(core.prepare_kept_letter(
                    &device_id,
                    &pane_id,
                    &terminal_id,
                    *command,
                ));
            }
            Command::DeliveryPrepare {
                device_id,
                pane_id,
                expected,
                hint,
                command,
                reply,
            } => {
                let _ = reply.send(core.prepare_delivery(
                    &device_id,
                    &pane_id,
                    &expected,
                    hint.as_deref(),
                    *command,
                ));
            }
            Command::SetDesk { platform, reply } => {
                core.set_desk(platform);
                let _ = reply.send(());
            }
            Command::SetHerdrImport { machine } => core.set_herdr_import(machine),
            Command::HerdrImportShown { reply } => {
                let _ = reply.send(core.herdr_import_shown());
            }
            Command::SetFileRoots { roots, reply } => {
                // This node holds the opened roots while the core pins their
                // identities; the previous set closes once it is replaced.
                let (held, identities) = hide_node::hold_roots(roots);
                core.set_file_roots(hide_core::FileRoots::from_identities(identities));
                *held_roots = held;
                let _ = reply.send(Ok(()));
            }
            Command::Dispatch {
                event,
                screen,
                reply,
            } => {
                let _ = match screen {
                    Some(screen) => core.dispatch_bytes_from(&event, screen),
                    None => core.dispatch_bytes(&event),
                };
                let _ = reply.send(Ok(()));
            }
            Command::DeviceChannel { device_id, reply } => {
                let _ = reply.send(core.node_link(&device_id));
            }
            Command::RegisteredPaths { device_id, reply } => {
                let _ = reply.send(core.registered_paths(&device_id));
            }
            Command::DeskFilesInUse { reply } => {
                let _ = reply.send(core.desk_files_in_use());
            }
            Command::DeskHoldFiles { files, reply } => {
                core.desk_hold_files(files);
                let _ = reply.send(());
            }
            Command::InputFilesInUse { reply } => {
                let _ = reply.send(core.input_files_in_use());
            }
            Command::InputWaits { pane_id, reply } => {
                let _ = reply.send(core.input_waits(&pane_id));
            }
            Command::InputQueue { pane_id, reply } => {
                let _ = reply.send(core.input_queue(&pane_id));
            }
            Command::Leftover { pane_id, reply } => {
                let _ = reply.send(core.leftover(&pane_id));
            }
            Command::ComposerKind { pane_id, reply } => {
                let _ = reply.send(core.composer_kind(&pane_id));
            }
            Command::QueueInput {
                pane_id,
                text,
                paths,
                bytes,
                stage_id,
                reply,
            } => {
                let _ = reply.send(core.queue_input(&pane_id, text, paths, bytes, stage_id));
            }
            Command::Interrupt {
                pane_id,
                step,
                reply,
            } => {
                let _ = reply.send(core.interrupt(&pane_id, step));
            }
            Command::WorkspaceRemoteRoutes { reply } => {
                let _ = reply.send(core.workspace_remote_routes());
            }
            Command::DeviceEngine { device_id, reply } => {
                let _ = reply.send(core.device_engine(&device_id));
            }
            Command::InputAttach { device_id, reply } => {
                let _ = reply.send(core.input_attach(&device_id));
            }
            Command::FolderCall { folder, reply } => {
                let _ = reply.send(core.folder_call(&folder));
            }
            Command::AgentLooks { pane_id, reply } => {
                let _ = reply.send(core.agent_looks(&pane_id));
            }
            Command::ThreadLooks { thread, reply } => {
                let _ = reply.send(core.thread_looks(thread));
            }
            Command::PaneConversation { pane_id, reply } => {
                let _ = reply.send(core.pane_conversation(&pane_id));
            }
            Command::ThreadSessions {
                session,
                updates,
                mut parts,
                reply,
            } => {
                let sessions = core.thread_sessions(&session, &updates, &mut parts);
                let _ = reply.send((parts, sessions));
            }
            Command::CheckoutChanges {
                device_id,
                checkout_path,
                committed,
                reply,
            } => {
                let _ = reply.send(core.prepare_checkout_changes(
                    &device_id,
                    &checkout_path,
                    committed,
                ));
            }
            Command::PrFile {
                workspace_id,
                number,
                head,
                path,
                reply,
            } => {
                let _ = reply.send(core.prepare_pr_file(&workspace_id, number, &head, &path));
            }
            Command::InputGate { reply } => {
                let _ = reply.send(core.input_gate());
            }
            Command::InboundRefusal { node, reply } => {
                let _ = reply.send(core.inbound_refusal(&node));
            }
            Command::DeviceSwitchSource { device, reply } => {
                let _ = reply.send(core.device_switch_source(&device));
            }
            Command::DeviceTerminals { device, reply } => {
                let _ = reply.send(core.device_terminals(&device));
            }
            Command::DeviceSwitchLanded { device, key, reply } => {
                let _ = reply.send(core.device_switch_landed(&device, &key));
            }
            Command::InboundNode {
                node,
                label,
                arrived,
                reply,
            } => {
                let _ = reply.send(core.accept_inbound_node(&node, &label, arrived));
            }
            Command::BrowserRouteSource {
                device_id,
                checkout_path,
                view_id,
                load,
                reply,
            } => {
                let _ = reply.send(core.browser_route_source(
                    &device_id,
                    &checkout_path,
                    &view_id,
                    load,
                ));
            }
            Command::OutsideGrants { reply } => {
                let _ = reply.send(core.outside_grants());
            }
            Command::WorkspaceQuery {
                device_id,
                pane_id,
                query,
                reply,
            } => {
                let _ = reply.send(core.workspace_control_query(&device_id, &pane_id, query));
            }
            Command::LinksScope { context, reply } => {
                let _ = reply.send(core.links_scope(&context));
            }
            Command::DeskGrantLive {
                device_id,
                grant,
                reply,
            } => {
                let _ = reply.send(core.desk_grant_live(&device_id, grant));
            }
            Command::Session(ask) => match ask {
                SessionAsk::Scope { context, reply } => {
                    let _ = reply.send(core.session_scope(&context));
                }
                SessionAsk::Agent { id, reply } => {
                    let _ = reply.send(core.agent_session(&id));
                }
                SessionAsk::Facts { sessions, reply } => {
                    let _ = reply.send(core.session_facts(&sessions));
                }
                SessionAsk::Pulls { record, reply } => {
                    let _ = reply.send(Box::new(core.session_record_pulls(*record)));
                }
                SessionAsk::Rename {
                    session,
                    name,
                    stored_manual,
                    reply,
                } => {
                    let _ = reply.send(core.rename_session(&session, &name, stored_manual));
                }
            },
            Command::MemoryScope {
                context,
                pane,
                asks,
                brief,
                reply,
            } => {
                // A Hide Bot seat's hooks are answered for its bot's working
                // project, as a pane's are for its checkout, and with its
                // bot's own Memory beside it (ADR 0068); a seat with no
                // project gets no project Memory and no project sessions.
                let give = asks.and_then(|(pane, session)| {
                    core.asks_give_scope(&context.device_id, &pane, &session)
                });
                let (context, bot) = match hide_core::workspace_control::Caller::parse(&pane) {
                    hide_core::workspace_control::Caller::Desk { grant } => {
                        (core.desk_seat_context(grant), core.desk_seat_memory(grant))
                    }
                    _ => (Some(context), None),
                };
                let brief = context.as_ref().and_then(|context| {
                    brief.and_then(|(pane, session)| core.brief_scope(context, &pane, &session))
                });
                let project = match &context {
                    Some(context) => core.memory_scope(context, &pane),
                    None => Err("project_unresolved"),
                };
                let _ = reply.send((MemoryScopes { project, bot }, give, brief));
            }
            Command::FoldAsk {
                device_id,
                pane_id,
                expected,
                id,
                reply,
            } => {
                let _ = reply.send(core.fold_ask_scope(&device_id, &pane_id, &expected, &id));
            }
            Command::WorkspaceAction {
                device_id,
                pane_id,
                expected,
                request_id,
                action,
                material,
                reply,
            } => {
                let _ = reply.send(core.workspace_control_action(
                    &device_id,
                    &pane_id,
                    &expected,
                    &request_id,
                    action,
                    *material,
                ));
            }
            Command::WorkspacePrepare {
                device_id,
                pane_id,
                expected,
                request_id,
                action,
                reply,
            } => {
                let _ = reply.send(core.workspace_control_prepare_action(
                    &device_id,
                    &pane_id,
                    &expected,
                    &request_id,
                    &action,
                ));
            }
            Command::Snapshot {
                have_revision,
                reply,
            } => {
                let _ = reply.send(core.snapshot_delta_payload(have_revision));
            }
            Command::Shutdown => break,
        }
    }
}

#[cfg(test)]
impl CoreHandle {
    /// A core with no registered checkout.
    pub(crate) fn bare(directory: &std::path::Path) -> Self {
        Self::spawn(
            hide_core::CoreOptions {
                schema_version: crate::state_file::SCHEMA_VERSION,
                home: None,
                node_id: hide_core::node::NodeId::parse("test-node").unwrap(),
                app_state_path: directory.join("core-state.json").display().to_string(),
                host_helper_root: None,
                host_cli_dir: None,
                workspace_views_path: None,
                shortcut_import_path: None,
                local_issues_path: None,
                machine_name: None,
                windows_drives: None,
                account_state_folder: false,
            },
            Default::default(),
            None,
            hide_host::kit::Installation::default(),
        )
        .unwrap()
    }

    /// Keeps the owner thread busy until the answered sender is dropped, as
    /// long work there does, with every screen told of a change it has to
    /// read from it.
    pub(crate) fn hold_owner(&self) -> Sender<()> {
        let (release, released) = mpsc::channel::<()>();
        let (holding, held) = mpsc::channel();
        self.commands
            .send(Command::OnOwner(Box::new(move |_| {
                holding.send(()).unwrap();
                let _ = released.recv();
            })))
            .unwrap();
        held.recv().unwrap();
        self.notify.send(()).unwrap();
        release
    }
}

/// The runtime's part of a `hide session` command.
pub enum SessionAsk {
    Scope {
        context: Context,
        reply: Sender<Option<hide_core::links::session_command::SessionScope>>,
    },
    Agent {
        id: String,
        reply: Sender<Option<hide_core::links::ledger::SessionIdentity>>,
    },
    Facts {
        sessions: Vec<hide_core::links::ledger::SessionIdentity>,
        reply: Sender<Vec<hide_core::links::session_command::SessionFacts>>,
    },
    Pulls {
        record: Box<hide_core::links::ledger::SessionRecord>,
        reply: Sender<Box<hide_core::links::ledger::SessionRecord>>,
    },
    Rename {
        session: hide_core::links::ledger::SessionIdentity,
        name: String,
        stored_manual: Option<String>,
        reply: Sender<Result<Option<hide_core::session_names::HideName>, &'static str>>,
    },
}

/// A `hide session` command's runtime part, asked of the core's owner
/// thread from the caller's blocking task.
impl hide_core::links::session_command::SessionHost for CoreHandle {
    fn agent_session(&self, id: &str) -> Option<hide_core::links::ledger::SessionIdentity> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::Session(SessionAsk::Agent {
                id: id.to_owned(),
                reply,
            }))
            .ok()?;
        rx.recv().ok().flatten()
    }

    fn facts(
        &self,
        sessions: Vec<hide_core::links::ledger::SessionIdentity>,
    ) -> Option<Vec<hide_core::links::session_command::SessionFacts>> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::Session(SessionAsk::Facts { sessions, reply }))
            .ok()?;
        rx.recv().ok()
    }

    fn lay_pulls(
        &self,
        record: hide_core::links::ledger::SessionRecord,
    ) -> Option<hide_core::links::ledger::SessionRecord> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::Session(SessionAsk::Pulls {
                record: Box::new(record),
                reply,
            }))
            .ok()?;
        rx.recv().ok().map(|record| *record)
    }

    fn rename(
        &self,
        session: hide_core::links::ledger::SessionIdentity,
        name: String,
        stored_manual: Option<String>,
    ) -> Result<Option<hide_core::session_names::HideName>, &'static str> {
        let (reply, rx) = mpsc::channel();
        self.commands
            .send(Command::Session(SessionAsk::Rename {
                session,
                name,
                stored_manual,
                reply,
            }))
            .map_err(|_| "core_unavailable")?;
        rx.recv().map_err(|_| "core_unavailable")?
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use hide_node::terminal::device::{DeviceTerminals, LineLink, LineRefused};
    use hide_node_link::terminal::{TerminalNode, TerminalRoutes};

    use super::*;

    /// A link that takes every line, and tells the test when its writer
    /// let go of it.
    struct Open {
        _released: mpsc::Sender<()>,
    }

    impl LineLink for Open {
        fn send_line(&self, _line: &[u8]) -> Result<(), LineRefused> {
            Ok(())
        }
        fn end(&self, _reason: &str) {}
    }

    /// The catalog's caller waits while the answer says a read is on its
    /// way, the model lists' or an added agent's test, and an answer from a
    /// Hide before the test (a 1.4.3 machine's own catalog names no
    /// `acp_tests_pending`) is one that waits for nothing.
    #[test]
    fn a_catalog_answer_waits_only_on_what_it_says_is_on_its_way() {
        use serde_json::json;
        let older = json!({"machine": "mac", "installed_known": true, "items": []});
        assert!(!catalog_pending(&older));
        assert!(!catalog_pending(
            &json!({"models_read_pending": false, "acp_tests_pending": false})
        ));
        assert!(catalog_pending(&json!({"models_read_pending": true})));
        assert!(catalog_pending(
            &json!({"models_read_pending": false, "acp_tests_pending": true})
        ));
    }

    #[test]
    fn a_command_that_panics_is_given_up_alone_and_the_core_answers_the_next() {
        let directory = tempfile::tempdir().unwrap();
        let core = CoreHandle::bare(directory.path());
        for _ in 0..2 {
            let answer = core.on_owner(|_| -> () { panic!("planted") });
            assert!(answer.is_err(), "its caller hears that no reply came");
        }
        assert_eq!(core.registered_paths("nowhere"), Ok(Vec::new()));
        core.dispatch(br#"{"schema_version":1,"kind":"unknown"}"#.to_vec())
            .unwrap();
    }

    /// A core stopped in its process, as a Herdr move stops it before the
    /// core role starts again, gives up this machine's panes: the next core
    /// takes their ownership at once, or its engine never lays the panes out
    /// again (the move's restored panes waited for an owner that never let
    /// go).
    #[test]
    fn a_core_stopped_in_its_process_gives_up_the_panes_for_the_next_one() {
        let directory = tempfile::tempdir().unwrap();
        let panes =
            || hide_kit::panes::Panes::open(directory.path(), directory.path(), |_| {}).unwrap();
        let core = CoreHandle::bare(directory.path());
        // The engine takes the panes as it opens, on a thread of its own.
        let started = Instant::now();
        while panes().acquire(Duration::ZERO).is_ok() {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "the core's engine never took this machine's panes"
            );
            thread::yield_now();
        }
        // The daemon's stop ends the core while its routes still hold the
        // handle, as `RunningDaemon` does.
        core.shutdown();
        assert!(
            panes().acquire(Duration::from_secs(5)).is_ok(),
            "the stopped core still owns this machine's panes"
        );
        drop(core);
    }

    /// Dropping the core's handle while a device's terminals are linked
    /// ends the terminal router, and with it this machine's terminal
    /// service, its sessions and their attach children: a device's node
    /// reports to the router that holds it, so the two kept each other.
    #[test]
    fn dropping_the_handle_with_a_device_linked_ends_its_terminals() {
        let directory = tempfile::tempdir().unwrap();
        let core = CoreHandle::bare(directory.path());
        let (link, released) = mpsc::channel();
        let device = DeviceTerminals::start(
            "mini",
            Arc::new(Open { _released: link }),
            Arc::clone(&core.terminals) as Arc<dyn DeviceSink>,
        )
        .unwrap();
        core.terminals
            .install_device("mini", Arc::new(device) as Arc<dyn TerminalNode>);
        let router = Arc::downgrade(&core.terminals);
        drop(core);
        // The link's writer ends once its device is removed.
        assert_eq!(
            released.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected),
            "the device's link writer outlived the core's handle"
        );
        let started = Instant::now();
        while router.upgrade().is_some() {
            assert!(
                started.elapsed() < Duration::from_secs(1),
                "the terminal router outlived the core's handle"
            );
            thread::yield_now();
        }
    }
}

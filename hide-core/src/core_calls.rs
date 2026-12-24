//! What two cores say to each other about their agents (PRD
//! device-connect-iroh D-71, D-72): a letter, its answer, and a read or a
//! start one asks of the other.
//!
//! These are the core's own types. The daemon carries them on the
//! connection between the two machines (`hide_peer_protocol::core`) and
//! hands what arrives back in; the core decides everything about them
//! (`runtime::core_calls`, `access::core_admit`). A machine is named here
//! by its connection id, which is what the daemon knows a connection by;
//! the core reads the machine's device id and standing from the paired
//! machines it was told (`crate::peer_machines`).

use std::time::Duration;

use serde_json::Value;

pub use crate::address::CoreItem;
use crate::delivery::worker::{Client, Effect, Prepared};

/// Who asks a read or a start of another core, as its own core names it:
/// an agent by its registration while it has one, its pane otherwise, and
/// the name it goes by there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Party {
    pub item: CoreItem,
    pub id: String,
    pub name: String,
}

/// One agent of a core by its registration there, and the name it goes by.
/// A letter is between agents, never panes (PRD letters-missions-simplify
/// D-21).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agent {
    pub id: String,
    pub name: String,
}

impl From<Agent> for Party {
    fn from(agent: Agent) -> Self {
        Self {
            item: CoreItem::Agent,
            id: agent.id,
            name: agent.name,
        }
    }
}

/// A letter on its way from one core to another. `id` is the sending
/// core's own id for it: with the sending machine it names the letter on
/// the connection, and its answer names it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Letter {
    pub id: String,
    pub from: Agent,
    /// The recipient's registration on the receiving core, by its id or
    /// the name it registered under. Unread for a reply.
    pub to: String,
    /// For a reply, the id the receiving core gave the letter it answers:
    /// that letter went the other way, so the id is the receiver's own.
    pub reply_to: Option<String>,
    pub kind: String,
    pub intent: String,
    pub body: String,
    /// Sent with `--now`.
    pub now: bool,
}

/// What the receiving core made of a letter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It keeps the letter for `recipient`, the agent as it names it.
    Taken { recipient: Agent },
    /// It keeps nothing of it, and why: the code a local send is refused
    /// with, or `no_recipient` when the agent it was for ended with no
    /// agent after it.
    Refused { reason: String },
}

/// A read, a typed send or a start an agent of one core asks of another.
#[derive(Clone, Debug)]
pub enum Asked {
    /// `hide agent list`, `hide agent show` or a `hide agent spawn` with no
    /// parent.
    Delivery(Box<crate::delivery::Command>),
    /// `hide pane read`, `hide agent read` or `hide pane send`.
    Pane(crate::pane_command::PaneCommand),
}

/// The connection to the other cores, as the core uses it. The daemon
/// hands one in at its start (`Core::set_core_link`); a core without one
/// reaches no other core.
pub trait CoreLink: Send + Sync {
    /// Asks the core of machine `key` for `asked` on behalf of `from`, and
    /// waits for its answer at most `within`: what that core answered, or
    /// the refusal's code. Called off the core's lock.
    fn call(
        &self,
        key: &str,
        from: &Party,
        asked: &Asked,
        within: Duration,
    ) -> Result<Value, String>;

    /// Asks the core of machine `key` for its settings a person may copy
    /// onto this machine (mission-121, `crate::settings_copy`), and waits
    /// for its answer at most `within`: the settings it handed, or the
    /// refusal's code. Asked only of a machine whose hello named
    /// `settings_copy`. Called off the core's lock.
    fn settings(&self, key: &str, within: Duration) -> Result<Value, String>;

    /// Asks the core of machine `key` for its store of skills and MCP
    /// servers to take in here (mission-121), and waits for it at most
    /// `within`: the `hide_kit::store::StoreExport` it handed, or the
    /// refusal's code. Asked only of a machine whose settings listed its
    /// store. Called off the core's lock.
    fn store(&self, key: &str, within: Duration) -> Result<Vec<u8>, String>;

    /// Asks the core of machine `key` for the usage days it counted
    /// (`crate::usage_ledger::peer_days`), from the first day `ask` names,
    /// and waits for its answer at most `within`: the answer, or the
    /// refusal's code. Asked only of a machine this one opens whose hello
    /// named `usage_days`. Called off the core's lock.
    fn usage(&self, key: &str, ask: Value, within: Duration) -> Result<Value, String>;

    /// Asks the core of machine `key` for its own agent catalog, which it
    /// keeps as a Hide of its own (with-hide/hide#3747), and waits for its
    /// answer at most `within`: the catalog, once that machine's own wait
    /// for a model read is over, or the refusal's code. Asked only of a
    /// machine this one opens whose hello named `agent_catalog`. Called off
    /// the core's lock.
    fn catalog(&self, key: &str, within: Duration) -> Result<Value, String>;

    /// Asks the core of machine `key` about a folder or reports the child
    /// that started there. Waits at most `within` for its kind, canonical
    /// root or refusal. Asked only of a machine this one opens whose
    /// hello named `project_kind`. Called off the core's lock.
    fn project(&self, key: &str, command: Value, within: Duration) -> Result<Value, String>;

    /// Asks the core of machine `key` to count and send a call a bot here
    /// makes in a thread of that machine (`hide_peer_protocol::bots::Call`,
    /// PRD bot-other-device), and waits for its answer at most `within`: what
    /// the call was given, or the refusal's code. Asked only of a machine
    /// whose hello named `bot_talk`. Called off the core's lock.
    fn bot_call(&self, key: &str, call: Value, within: Duration) -> Result<Value, String>;

    /// The letters or the bot messages that wait to go to another core, or
    /// this machine's bots, changed. Called under the core's lock: it only
    /// signals.
    fn outbox_moved(&self);
}

/// This machine's usage days as the ledger last read them, for a machine
/// that opens it: [`UsageRead::run`] builds the answer off the core's
/// thread and lock.
pub struct UsageRead {
    pub(crate) device: String,
    pub(crate) own: crate::usage_ledger::worker::Own,
}

impl UsageRead {
    /// The answer to `ask`, the asking machine's JSON.
    pub fn run(self, ask: Value) -> Result<Value, String> {
        let ask: crate::usage_ledger::peer_days::Ask =
            serde_json::from_value(ask).map_err(|_| "invalid_request".to_owned())?;
        if ask
            .since
            .as_deref()
            .is_some_and(|day| day.parse::<jiff::civil::Date>().is_err())
        {
            return Err("invalid_request".to_owned());
        }
        let answer = crate::usage_ledger::peer_days::answer(
            &self.own.daily,
            &self.own.ai,
            &self.device,
            ask.since.as_deref(),
        )?;
        serde_json::to_value(answer).map_err(|_| "invalid_response".to_owned())
    }
}

/// A copy of this machine's store another machine asked for, read on this
/// machine's kit worker: [`StoreRead::run`] waits for it off the core's
/// thread and lock.
pub struct StoreRead {
    pub(crate) key: String,
    pub(crate) answered: std::sync::mpsc::Receiver<Result<hide_kit::store::StoreExport, String>>,
}

impl StoreRead {
    /// The store as the JSON that crosses, once the kit worker read it, at
    /// most `within`. Nothing of it is logged but how many items it holds.
    pub fn run(self, within: Duration) -> Result<Vec<u8>, String> {
        let export = match self.answered.recv_timeout(within) {
            Ok(export) => export?,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return Err("store_timeout".into()),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err("store_unavailable".into());
            }
        };
        crate::diagnostic!(serde_json::json!({
            "component": "settings_copy",
            "kind": "settings_copy.store_handed",
            "peer": self.key.get(..16).unwrap_or(&self.key),
            "items": export.items.len(),
            "left_out": export.left_out.len(),
            "refused": export.refused.as_ref().map(|refusal| refusal.cause),
        }));
        serde_json::to_vec(&export).map_err(|_| "invalid_response".to_owned())
    }
}

/// A failure of this core's own letter store, which says nothing about the
/// letter: the sending core keeps it and sends it again.
pub fn passes(code: &str) -> bool {
    matches!(
        code,
        "delivery_unavailable" | "ledger_unavailable" | "delivery_timeout"
    )
}

/// The end a letter takes when no agent is there to take it.
pub(crate) const NO_RECIPIENT: &str = "no_recipient";

/// What the receiving core answers a letter with: `prepared` is what
/// `Core::prepare_core_letter` made of it. An error is this core's own
/// store failing, which says nothing of the letter, so nothing is answered
/// and the sending core asks again; every other refusal is the letter's
/// outcome, which ends it for its sender.
pub fn take(prepared: Result<Taking, String>, within: Duration) -> Result<Outcome, String> {
    match prepared {
        Ok(taking) => taking.run(within),
        Err(code) if passes(&code) => Err(code),
        Err(reason) => Ok(Outcome::Refused { reason }),
    }
}

/// A letter of another core, admitted: either this core already keeps it,
/// and answers as it stands, or it is ready to be kept.
pub enum Taking {
    Kept(Outcome),
    Keep(Box<Keeping>),
}

/// A letter of another core ready to be kept.
pub struct Keeping {
    pub(crate) prepared: Prepared,
    pub(crate) client: Client,
    /// The sending core's id for the letter.
    pub(crate) core_id: String,
    pub(crate) recipient: Agent,
}

impl Taking {
    /// Keeps the letter, off the core's lock. An error is this core's own
    /// store failing, after which the letter is asked again; every other
    /// refusal is the letter's outcome.
    pub fn run(self, within: Duration) -> Result<Outcome, String> {
        let keeping = match self {
            Self::Kept(outcome) => return Ok(outcome),
            Self::Keep(keeping) => *keeping,
        };
        let Keeping {
            prepared,
            client,
            core_id,
            recipient,
        } = keeping;
        let kept = prepared.run(within).and_then(|letter| {
            let id = letter["id"]
                .as_str()
                .ok_or("letter_unavailable")?
                .to_owned();
            // The same letter asked again names the same id, so a name
            // lost between the two is written by the next ask.
            client.submit(Effect::CoreName { id, core_id }, within)?;
            Ok(letter["state"] == NO_RECIPIENT)
        });
        match kept {
            // Its agent ended with no agent after it, or is closed: the
            // store kept the letter only to end it.
            Ok(true) => Ok(Outcome::Refused {
                reason: NO_RECIPIENT.into(),
            }),
            Ok(false) => Ok(Outcome::Taken { recipient }),
            Err(code) if passes(&code) => Err(code),
            Err(reason) => Ok(Outcome::Refused { reason }),
        }
    }
}

/// What another core answered for a letter of this one, or what this core
/// found of a letter it cannot send, ready to be written.
pub struct Settle {
    pub(crate) client: Client,
    pub(crate) effect: Effect,
}

impl Settle {
    /// Writes it, off the core's lock.
    pub fn run(self, within: Duration) -> Result<(), String> {
        self.client.submit(self.effect, within).map(drop)
    }
}

/// What of this machine's bots waits to go to one machine's core
/// (`Runtime::desk_bot_outbox`).
#[derive(Clone, Default)]
pub struct BotOutbox {
    /// This machine's bots as that one is told them, whole; none for a
    /// machine that may not read them.
    pub bots: Option<Vec<hide_peer_protocol::bots::Bot>>,
    /// The messages it has not answered yet, each under its own id.
    pub messages: Vec<hide_peer_protocol::core::CoreMessage>,
}

/// A message about bots taken in: what it changed waits to be on disk before
/// it is answered.
pub struct BotTaking {
    pub(crate) id: String,
    /// The writes to wait for, or the code it is refused with; none for a
    /// message that takes no answer.
    pub(crate) taken: Option<Result<Vec<crate::latest_file::Written>, String>>,
}

impl BotTaking {
    /// The answer to write back, off the core's lock and thread; none for a
    /// message that takes none, and for one this core's own store could not
    /// keep, which then comes again.
    pub fn settle(self, within: Duration) -> Option<hide_peer_protocol::core::CoreMessage> {
        use hide_peer_protocol::core::CoreMessage;
        let id = self.id;
        match self.taken? {
            Ok(writes) => {
                for write in &writes {
                    if let Err(reason) = write.wait(within) {
                        crate::diagnostic!(serde_json::json!({
                            "component": "desk", "kind": "desk.bot_message_unsaved",
                            "message": id, "reason": reason,
                        }));
                        return None;
                    }
                }
                Some(CoreMessage::BotTaken { id })
            }
            Err(code) if crate::runtime::bot_message_passes(&code) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "desk", "kind": "desk.bot_message_not_kept",
                    "message": id, "code": code,
                }));
                None
            }
            Err(reason) => Some(CoreMessage::BotRefused { id, reason }),
        }
    }
}

/// The letters that wait to go to one machine's core, and the ends of
/// those this core cannot send (`Runtime::core_outbox`).
#[derive(Default)]
pub struct Outbox {
    pub letters: Vec<Letter>,
    pub(crate) ended: Vec<Settle>,
}

impl Outbox {
    /// Writes the ends, off the core's lock, and gives the letters to send.
    /// An end the store did not take is found again at the next ask.
    pub fn settled(self, within: Duration) -> Vec<Letter> {
        for end in self.ended {
            let _ = end.run(within);
        }
        self.letters
    }
}

/// A read or a start another core asked for, admitted and ready to run.
pub enum Call {
    Delivery(Box<Prepared>),
    Pane(Box<crate::pane_command::Prepared>),
}

impl Call {
    /// Runs it, off the core's lock: its answer, or the refusal's code.
    pub fn run(self, within: Duration) -> Result<Value, String> {
        match self {
            Self::Delivery(prepared) => prepared.run(within),
            Self::Pane(prepared) => prepared.run(),
        }
    }
}

/// `hide agent catalog` as the core answers it: here, from what this core
/// keeps, or asked of the core of the paired machine the command names,
/// which keeps its own agents' switches (with-hide/hide#3747).
pub enum Catalog {
    Answer(Value),
    Asked(CatalogAsk),
}

/// `hide device` as the core answers it: here, or asked of the machine the
/// command names.
pub enum DeviceAnswer {
    Answer(Value),
    Asked(DeviceLeftoverAsk),
}

/// How long [`DeviceLeftoverAsk::run`] waits for the machine's kit; whoever
/// asks the core waits longer, so its reason arrives.
pub const DEVICE_LEFTOVER_WAIT: std::time::Duration = crate::kit::KIT_TIMEOUT;

/// `hide device leftover`, asked of the node of the machine it names:
/// [`Self::run`] asks it off the core's lock, and the node's own lock on the
/// account's kit orders it with any pass under way there.
pub struct DeviceLeftoverAsk {
    pub(crate) node: std::sync::Arc<dyn crate::node_access::NodeLink>,
    pub(crate) device: String,
    pub(crate) cli_dir: String,
    pub(crate) remove: bool,
}

impl DeviceLeftoverAsk {
    /// What the app left there, or what came off, what was left on purpose
    /// and what could not come off, by the kit's piece names; or the
    /// refusal's code.
    pub fn run(self) -> Result<Value, String> {
        use hide_kit::RemoveOutcome;
        use hide_node_link::protocol::{AppBeside, Call, KitAction};
        let answer = crate::node_access::call_as::<AppBeside>(
            self.node.as_ref(),
            Call::Kit {
                action: KitAction::App {
                    remove: self.remove,
                },
                cli_dir: self.cli_dir,
                retirement_projects: Vec::new(),
            },
            DEVICE_LEFTOVER_WAIT,
        );
        let report = match answer {
            Ok(AppBeside::Left { running, .. }) if self.remove && running => {
                return Err("device_app_running".into());
            }
            Ok(AppBeside::Left {
                running,
                present,
                pieces,
            }) => {
                return Ok(serde_json::json!({
                    "device_id": self.device, "running": running, "app_present": present, "pieces": pieces,
                }));
            }
            Ok(AppBeside::Removed(report)) => report,
            Ok(AppBeside::Own) => return Err("device_app_own".into()),
            Err(error) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "kit", "kind": "device.app_unread",
                    "device_id": self.device, "remove": self.remove,
                    "reason": error.to_string(),
                }));
                return Err("machine_unavailable".into());
            }
        };
        let (mut removed, mut kept, mut failed) = (Vec::new(), Vec::new(), Vec::new());
        let pieces = report
            .components
            .into_iter()
            // The old coordination's folders are no part of the app's.
            .filter(|(id, _)| *id != hide_kit::ComponentId::CoordinationRetirement)
            .map(|(id, outcome)| (id.code().to_owned(), outcome))
            .chain(
                report
                    .agents
                    .into_iter()
                    .filter(|(piece, _)| piece != "store"),
            );
        for (piece, outcome) in pieces {
            let why = |reason| serde_json::json!({ "piece": piece, "reason": reason });
            match outcome {
                RemoveOutcome::Removed => removed.push(piece),
                RemoveOutcome::Kept { reason } => kept.push(why(reason)),
                RemoveOutcome::Failed { reason } => failed.push(why(reason)),
                RemoveOutcome::Absent => {}
            }
        }
        let value = serde_json::json!({
            "device_id": self.device, "removed": removed, "kept": kept, "failed": failed,
        });
        crate::diagnostic!(serde_json::json!({
            "component": "kit", "kind": "device.app_removed", "answer": value,
        }));
        Ok(value)
    }
}

/// The catalog of a paired machine, asked of its own core: [`Self::run`]
/// asks it off the core's lock.
pub struct CatalogAsk {
    pub(crate) link: std::sync::Arc<dyn CoreLink>,
    /// The machine's connection id.
    pub(crate) key: String,
    /// The id this core knows the machine's device by, which the answer
    /// names: a device switched from a helper keeps an id its machine need
    /// not name itself by.
    pub(crate) device: String,
}

impl CatalogAsk {
    /// The paired machine's own catalog, named by the device id this core
    /// knows it by, or the refusal's code.
    pub fn run(self, within: Duration) -> Result<Value, String> {
        let mut answer = self.link.catalog(&self.key, within)?;
        let Some(fields) = answer.as_object_mut() else {
            return Err("invalid_response".to_owned());
        };
        fields.insert("machine".to_owned(), Value::String(self.device));
        Ok(answer)
    }
}

/// What a paired machine's own core answers a project ask with: what the
/// path is among its projects, or null where none of them holds it.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct ProjectThere {
    pub(crate) kind: Option<crate::runtime::CheckoutKind>,
    /// Only an updated host can admit an unlisted folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) root: Option<String>,
}

/// A folder of a paired machine a start with no branch names, which this
/// core lists no project for: that machine's own Hide keeps its projects,
/// so it is asked before anything is reserved (with-hide/hide#3755).
pub(crate) struct ProjectAsk {
    pub(crate) link: std::sync::Arc<dyn CoreLink>,
    /// The machine's connection id.
    pub(crate) key: String,
    pub(crate) folder: String,
}

/// The owner checks standing, then the daemon runs this off the owner
/// thread, like a forwarded delivery.
pub struct ProjectReply(pub(crate) Box<dyn FnOnce(Duration) -> Result<Value, String> + Send>);

impl ProjectReply {
    pub fn run(self) -> Result<Value, String> {
        // Leave time for the folder read and reply within the guest's
        // eight-second TARGET_CHECK_TIMEOUT.
        self.run_within(Duration::from_secs(6))
    }

    pub(crate) fn run_within(self, within: Duration) -> Result<Value, String> {
        (self.0)(within)
    }
}

impl ProjectAsk {
    pub(crate) fn run(
        &self,
        open: bool,
        started: Option<&str>,
        within: Duration,
    ) -> Result<Option<String>, String> {
        let mut command = serde_json::json!({"path": self.folder});
        if open {
            command["open"] = Value::Bool(true);
        }
        if let Some(pane) = started {
            command["started"] = Value::String(pane.to_owned());
        }
        let answer = self
            .link
            .project(&self.key, command, within)
            .map_err(|code| match code.as_str() {
                "delivery_timeout" | "capacity" => {
                    crate::diagnostic!(serde_json::json!({
                        "component": "spawn", "kind": "project_ask_unanswered",
                        "peer": self.key.get(..16).unwrap_or(&self.key), "cause": code,
                    }));
                    "machine_unavailable".to_owned()
                }
                "spawn_project_loading" if started.is_some() => {
                    crate::coordination::refusal(&code, "started")
                }
                _ => crate::coordination::folder_refusal(code, "paired"),
            })?;
        let there: ProjectThere =
            serde_json::from_value(answer).map_err(|_| "invalid_response".to_owned())?;
        if there.kind.is_none() && open {
            let root = there.root.ok_or("update_needed")?;
            if !crate::project_open::valid_path(&root) || (started.is_some() && self.folder != root)
            {
                return Err("invalid_response".into());
            }
            return Ok(Some(root));
        }
        crate::runtime::CheckoutKind::admit_spawn(there.kind, &self.folder)?;
        Ok(None)
    }
}

/// A command of this core's agent that another core runs (`Prepared::run`,
/// `pane_command::Prepared::run`).
pub(crate) struct Forward {
    pub(crate) link: std::sync::Arc<dyn CoreLink>,
    /// The other machine's connection id.
    pub(crate) key: String,
    pub(crate) from: Party,
    pub(crate) asked: Asked,
}

impl Forward {
    /// The same ask, by `from`.
    pub(crate) fn asked_by(mut self, from: Party) -> Self {
        self.from = from;
        self
    }

    pub(crate) fn run(&self, within: Duration) -> Result<Value, String> {
        let result = self.link.call(&self.key, &self.from, &self.asked, within);
        // An independent start is forwarded whole. Older hosts report an
        // unlisted folder in the old refusal's detail, unlike a Git project.
        if let Asked::Delivery(asked) = &self.asked
            && let crate::delivery::Command::Agents {
                command:
                    crate::coordination::Command::Spawn {
                        repo: Some(folder),
                        branch: None,
                        ..
                    },
            } = asked.as_ref()
            && let Err(code) = result
        {
            if code == crate::runtime::CheckoutKind::unheld(folder) {
                return Err("update_needed".into());
            }
            return Err(crate::coordination::folder_refusal(code, "paired"));
        }
        result
    }
}

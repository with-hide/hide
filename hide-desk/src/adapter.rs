//! The agents Desk can talk to and how each starts (PRD Desk D-79, D-92).
//!
//! The list is Hide's catalog (`hide_agent_adapter::ADAPTERS`, the agents
//! Hide can start), each named by its agent name, so an agent the catalog
//! gains is Desk's once its ACP route is declared here; the match below is
//! exhaustive, so a new agent cannot be added without that decision. Each
//! speaks ACP one of two ways:
//! - its vendor's adapter, an npm package pinned with every dependency's
//!   integrity in `contracts/desk-adapters/<id>/` and run by the account's
//!   Node (Claude Code, Codex, Pi), installed when Desk is turned on;
//! - its own CLI's ACP mode (`omp --mode acp`, `agy acp`, `grok agent
//!   stdio`), which needs nothing installed.
//!
//! After them come the agents a definition file adds ([`Added`]): any
//! agent whose file names `[acp] run`, a built-in file's or the operator's,
//! spoken to through that program's own ACP mode.
//!
//! Either way it is the operator's own CLI that runs, the one Hide finds on
//! the account's `PATH`: a vendor's adapter is told where it is
//! ([`Pin::cli_variable`]).
//!
//! Each starts as it does in the operator's terminal (D-92): in its own
//! default mode, with the operator's own settings, sign-in, instructions and
//! extensions, and nothing Desk adds to make it ask. What it asks reaches
//! Hide as a permission request, which the operator's choice under Desk's
//! box answers ([`crate::permission`]).

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use hide_agent_adapter::definition::{self, Definition, MAX_ID_BYTES};
use hide_agent_adapter::{ADAPTERS, AgentAdapter, AgentId};
use hide_platform::programs::{self, Start};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::session::OpenError;

/// An agent kind as Desk names it on the wire and in its stores: one of the
/// catalog's agents by its agent name (`claude`, `codex`, `pi`, `omp`,
/// `agy`, `grok`), or any other kind as it was written, a definition file's
/// id. It is a name and nothing more: every kind a store or a frame holds
/// reads and writes back unchanged, whether or not this Hide can talk to it,
/// and what it can do is asked when it is used ([`Self::listed`],
/// [`Self::route`]). A kind no route is known for is an unknown agent: its
/// own row says so, and nothing is started for it.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AdapterId(Kind);

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
enum Kind {
    /// One of the catalog's agents, whose route is declared in [`route`].
    Builtin(AgentId),
    /// Any other kind, by its name.
    Named(Name),
}

/// A kind's name held in place, so an [`AdapterId`] stays a value that is
/// copied: at most [`MAX_ID_BYTES`] bytes, the rule every agent kind Hide
/// records passes (`definition::id_is_valid`).
#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct Name {
    bytes: [u8; MAX_ID_BYTES],
    len: u8,
}

impl Name {
    fn new(name: &str) -> Option<Self> {
        if !definition::id_is_valid(name) {
            return None;
        }
        let mut bytes = [0; MAX_ID_BYTES];
        bytes[..name.len()].copy_from_slice(name.as_bytes());
        Some(Self {
            bytes,
            len: name.len() as u8,
        })
    }

    fn as_str(&self) -> &str {
        // Only `new` makes one, from a `str` cut nowhere.
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or_default()
    }
}

impl std::fmt::Debug for Name {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_str().fmt(formatter)
    }
}

/// An agent a definition file adds to Desk's: the file names the program
/// that speaks ACP (`[acp] run`), and Desk talks to it through that.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Added {
    pub id: AdapterId,
    /// The definition's `name`.
    pub label: String,
    /// The program `[acp] run` starts, by its name.
    pub program: String,
    /// The words after it.
    pub args: Vec<String>,
    /// The line that signs the agent in (`[sign_in] run`), which a built-in
    /// file may name.
    pub sign_in: Option<String>,
    /// The commands that start its session over (`[desk] restart`).
    pub restart: Vec<String>,
}

/// The agents `definitions` add to Desk's, in their order: each definition
/// that names `[acp] run` and is not one of the catalog's agents whose route
/// is declared here, which is never read from a file. An agent Desk spoke with
/// by its file before the catalog had it (Hermes) stays one of these, so a bot
/// that was on it is on the same agent, asks as it did and needs no switch.
fn added_of(definitions: &[Definition]) -> Arc<[Added]> {
    definitions
        .iter()
        .filter(|definition| {
            hide_agent_adapter::builtin_adapter(&definition.id)
                .is_none_or(|row| route(row.key).is_none())
        })
        .filter_map(|definition| {
            let (program, args) = definition.acp_run.as_deref()?.split_first()?;
            Some(Added {
                id: AdapterId(Kind::Named(Name::new(&definition.id)?)),
                label: definition.name.clone(),
                program: program.clone(),
                args: args.to_vec(),
                sign_in: definition
                    .sign_in
                    .as_ref()
                    .map(|sign_in| sign_in.run.clone()),
                restart: definition.desk.restart.clone(),
            })
        })
        .collect()
}

/// `None` until a read of the definitions has been handed in.
static ADDED: RwLock<Option<Arc<[Added]>>> = RwLock::new(None);

thread_local! {
    /// Whether this thread keeps a table of its own ([`own_added`]).
    static OWNS: Cell<bool> = const { Cell::new(false) };
    /// That table: `None` until a read is handed in, as the process's is.
    static OWN: RefCell<Option<Arc<[Added]>>> = const { RefCell::new(None) };
}

/// The agents definition files add to Desk's as this process knows them:
/// the ones of the last read handed in ([`replace_added`]), and the
/// built-in files' before any. A thread that keeps a table of its own
/// ([`own_added`]) reads that one.
fn added() -> Arc<[Added]> {
    static BUILTIN: LazyLock<Arc<[Added]>> = LazyLock::new(|| added_of(definition::builtins()));
    let held = if OWNS.get() {
        OWN.with_borrow(Clone::clone)
    } else {
        ADDED.read().unwrap_or_else(PoisonError::into_inner).clone()
    };
    held.unwrap_or_else(|| Arc::clone(&BUILTIN))
}

/// Replaces the agents definition files add to Desk's with the ones
/// `definitions` hold. The core hands in each read of the definition folder
/// whole, beside `hide_agent_adapter::replace_copies`, so an edited or
/// removed file takes effect on the next read and nothing of an earlier one
/// stays; the folder's own caps bound the table. Answers what moved. A
/// thread that keeps a table of its own ([`own_added`]) replaces that one.
pub fn replace_added(definitions: &[Definition]) -> AddedMoved {
    let next = added_of(definitions);
    let before = added();
    let start = |one: &Added| (one.id, one.program.clone(), one.args.clone());
    let (was, is): (BTreeSet<_>, BTreeSet<_>) = (
        before.iter().map(start).collect(),
        next.iter().map(start).collect(),
    );
    let started: BTreeSet<AdapterId> = was.symmetric_difference(&is).map(|one| one.0).collect();
    let moved = AddedMoved {
        started: started.into_iter().collect(),
        words: before != next,
    };
    if OWNS.get() {
        OWN.set(Some(next));
    } else {
        *ADDED.write().unwrap_or_else(PoisonError::into_inner) = Some(next);
    }
    moved
}

/// Gives this thread a table of its own until the answer is dropped: from
/// here the thread replaces and reads that one, which holds the built-in
/// files' agents until a read is handed in, as a process's does, and which
/// no other thread reads.
///
/// For a test that hands in a read of the definitions: `cargo test` runs a
/// binary's tests as threads of one process, so the process's table is
/// every other test's too, and one test's agent was on another's bar.
///
/// # Panics
///
/// When the thread already keeps a table of its own: the first to be
/// dropped would hand the thread back to the process's table under the
/// other.
#[doc(hidden)]
pub fn own_added() -> OwnAdded {
    assert!(
        !OWNS.replace(true),
        "this thread already keeps added agents of its own"
    );
    OwnAdded(PhantomData)
}

/// A thread's own table of the agents definition files add ([`own_added`]),
/// which ends when this is dropped, on the thread that took it.
#[doc(hidden)]
#[must_use = "the thread reads the process's added agents again once this is dropped"]
pub struct OwnAdded(PhantomData<*const ()>);

impl Drop for OwnAdded {
    fn drop(&mut self) {
        OWN.set(None);
        OWNS.set(false);
    }
}

/// What a read of the definitions moved among the agents they add
/// ([`replace_added`]).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AddedMoved {
    /// The kinds whose start is not what it was: one a file adds, one whose
    /// file went, and one whose `[acp] run` was edited in place. What was
    /// read of the program it named before is not the new one's.
    pub started: Vec<AdapterId>,
    /// Whether anything at all moved, a name or a sign-in line included,
    /// which an agent is drawn by and its program is not started by.
    pub words: bool,
}

/// One adapter's pinned package.
pub struct Pin {
    pub package: &'static str,
    pub version: &'static str,
    /// The program's script inside the package folder.
    pub entry: &'static str,
    /// The package.json and package-lock.json `npm ci` installs from.
    pub manifest: &'static str,
    pub lock: &'static str,
    /// The variable that names to the adapter the CLI it starts. Without it
    /// the adapter runs one of its own choosing, which can be older than the
    /// operator's and refuse a model theirs answers with (#3618).
    pub cli_variable: &'static str,
    /// Whether the adapter can start a Windows batch file, which is what an
    /// npm or pnpm install puts on the `PATH`. One that cannot is given the
    /// program the launcher runs.
    pub starts_batch_files: bool,
}

/// How an agent speaks ACP.
pub enum Route {
    /// Its vendor's adapter, a pinned npm package Hide installs.
    Package(Pin),
    /// Its own CLI (the catalog's executable, or the program an added
    /// agent's `[acp] run` names), with these arguments.
    Native(Vec<String>),
}

impl AdapterId {
    pub const CLAUDE: Self = Self(Kind::Builtin(AgentId::ClaudeCode));
    pub const CODEX: Self = Self(Kind::Builtin(AgentId::Codex));
    pub const PI: Self = Self(Kind::Builtin(AgentId::Pi));
    pub const OMP: Self = Self(Kind::Builtin(AgentId::Omp));
    pub const ANTIGRAVITY: Self = Self(Kind::Builtin(AgentId::Antigravity));
    pub const GROK: Self = Self(Kind::Builtin(AgentId::Grok));

    /// The catalog's agents Desk speaks ACP with, in the catalog's order:
    /// the kinds every build names alike, whatever definition files add.
    fn builtins() -> impl Iterator<Item = AdapterId> {
        ADAPTERS
            .iter()
            .filter(|row| row.start.is_some())
            .filter_map(|row| Self::from_key(row.key))
    }

    /// Every agent Desk speaks ACP with now: the catalog's, in its order,
    /// then the ones definition files add, in theirs.
    pub fn all() -> impl Iterator<Item = AdapterId> {
        let added = added();
        Self::builtins()
            .chain(added.iter().map(|added| added.id))
            .collect::<Vec<_>>()
            .into_iter()
    }

    /// The agent `key` names, when Desk speaks ACP with it.
    pub fn from_key(key: AgentId) -> Option<Self> {
        route(key).map(|_| Self(Kind::Builtin(key)))
    }

    /// The catalog's agent this is, for one of them.
    pub fn key(self) -> Option<AgentId> {
        match self.0 {
            Kind::Builtin(key) => Some(key),
            Kind::Named(_) => None,
        }
    }

    /// Its row in the catalog, for one of the catalog's agents.
    pub fn catalog(self) -> Option<&'static AgentAdapter> {
        self.key().map(AgentId::adapter)
    }

    /// Its row among the agents definition files add, while one names it.
    pub fn added(self) -> Option<Added> {
        match self.0 {
            Kind::Builtin(_) => None,
            Kind::Named(_) => added().iter().find(|added| added.id == self).cloned(),
        }
    }

    /// Whether its own hooks give its session Memory at each start,
    /// compaction and prompt: one of the catalog's agents that declares
    /// Memory. A seat of any other is given its bot's Memory in its first
    /// message instead (ADR 0068).
    pub fn memory_by_hooks(self) -> bool {
        self.catalog().is_some_and(|row| row.memory.is_some())
    }

    /// Whether Desk speaks ACP with it now: one of the catalog's agents, or
    /// one a definition file adds as last read. A kind that is neither is an
    /// unknown agent, kept by its name alone.
    pub fn listed(self) -> bool {
        self.key().is_some() || self.added().is_some()
    }

    pub fn as_str(&self) -> &str {
        match &self.0 {
            Kind::Builtin(key) => key.adapter().engine_kind,
            Kind::Named(name) => name.as_str(),
        }
    }

    /// The id of its definition file, which the kit, Hide AI and a profile
    /// name an agent by: the catalog row's for one of its agents
    /// (`claude-code`), its own name for any other.
    pub fn definition_id(&self) -> &str {
        match &self.0 {
            Kind::Builtin(key) => key.adapter().id,
            Kind::Named(name) => name.as_str(),
        }
    }

    /// The kind `name` spells, whether or not Desk speaks with it: what a
    /// store or a frame holds reads through this, so a kind this Hide does
    /// not know is kept as written. `None` only for text that is no agent
    /// kind at all (`definition::id_is_valid`).
    pub fn named(name: &str) -> Option<Self> {
        Self::builtins()
            .find(|adapter| adapter.as_str() == name)
            .or_else(|| Name::new(name).map(|name| Self(Kind::Named(name))))
    }

    /// The agent Desk speaks with now that `id` names; `None` for any other
    /// kind. What takes a pick (a command line's `--kind`, a form) reads
    /// through this.
    pub fn parse(id: &str) -> Option<Self> {
        Self::named(id).filter(|adapter| adapter.listed())
    }

    /// Its name as a person reads it: the catalog's label, an added agent's
    /// definition name, and the kind as written for an unknown agent.
    pub fn label(self) -> Cow<'static, str> {
        match self.catalog() {
            Some(row) => Cow::Borrowed(row.label),
            None => Cow::Owned(
                self.added()
                    .map_or_else(|| self.as_str().to_owned(), |added| added.label),
            ),
        }
    }

    /// How it speaks ACP; `None` for an unknown agent, which never starts.
    pub fn route(self) -> Option<Route> {
        match self.0 {
            Kind::Builtin(key) => route(key),
            Kind::Named(_) => self.added().map(|added| Route::Native(added.args)),
        }
    }

    /// The pinned package Hide installs, for an agent spoken to through its
    /// vendor's adapter.
    pub fn pin(self) -> Option<Pin> {
        match self.key().and_then(route)? {
            Route::Package(pin) => Some(pin),
            Route::Native(_) => None,
        }
    }

    /// The agent's own CLI the process starts, which the operator installs:
    /// the catalog's executable, run by itself for an agent with its own ACP
    /// mode and by its vendor's adapter otherwise, and the program an added
    /// agent's `[acp] run` names. `None` for an unknown agent.
    pub fn own_cli(self) -> Option<Cow<'static, str>> {
        match self.catalog() {
            Some(row) => row.executables.first().copied().map(Cow::Borrowed),
            None => self.added().map(|added| Cow::Owned(added.program)),
        }
    }

    /// What the operator runs in a terminal to sign in (B6): the agent's own
    /// sign-in, which Desk uses as it is (D-81), as its definition file
    /// names it (`[sign_in] run`). Every one of the catalog's Desk agents
    /// names one, which this crate's tests check; an agent whose file names
    /// none signs in where it runs, so the line is its program's name, and
    /// an unknown agent has none.
    pub fn login_command(self) -> String {
        match self.catalog() {
            Some(row) => definition::builtin(row.id)
                .and_then(|definition| definition.sign_in.as_ref())
                .map(|sign_in| sign_in.run.clone())
                .unwrap_or_default(),
            None => self
                .added()
                .map(|added| added.sign_in.unwrap_or(added.program))
                .unwrap_or_default(),
        }
    }

    /// The commands Desk keeps out of the agent's own list, as its definition
    /// file names them (`[desk] left_out`, [`crate::commands`]); none for an
    /// agent a definition file adds.
    pub fn left_out(self) -> &'static [String] {
        self.catalog()
            .and_then(|row| definition::builtin(row.id))
            .map_or(&[], |definition| &definition.desk.left_out)
    }

    /// The commands that start the agent's session over, as its definition
    /// file names them (`[desk] restart`, [`crate::commands::restarts`]).
    pub fn restarts(self) -> Vec<String> {
        match self.added() {
            Some(added) => added.restart,
            None => hide_agent_adapter::definition::builtin(self.definition_id())
                .map(|definition| definition.desk.restart.clone())
                .unwrap_or_default(),
        }
    }

    /// How the adapter marks a turn that failed when it still answers the
    /// prompt as ended: codex-acp passes Codex's own thread status on, which
    /// is `systemError` only after a failed turn, and then writes the
    /// model's error as reply text and answers `end_turn` (letter-47671).
    /// An adapter that refuses the prompt itself, as Claude's does, needs
    /// none.
    pub fn failed_turn_mark(self) -> Option<FailedTurnMark> {
        match self.key()? {
            AgentId::Codex => Some(FailedTurnMark {
                pointer: "/_meta/codex/threadStatus/type",
                value: "systemError",
            }),
            _ => None,
        }
    }

    /// How the adapter refuses a prompt its agent's account has no usage left
    /// for, for one that says so: Claude Code's and Codex's name the refusal
    /// in the error's `data` (claude-agent-acp 0.99.1, codex-acp 2.5.0) and
    /// Grok by its own error code (1.0.116). Pi's and omp's connectors answer
    /// such a turn as an ordinary end, and Antigravity's refusal over ACP was
    /// not seen.
    pub fn usage_refusal(self) -> Option<UsageRefusal> {
        match self.key()? {
            AgentId::ClaudeCode => Some(UsageRefusal::Data {
                field: "errorKind",
                // A spent credit balance too, which the connector itself
                // files under the same exhausted quota.
                values: &["rate_limit", "billing_error"],
            }),
            AgentId::Codex => Some(UsageRefusal::Data {
                field: "codexErrorInfo",
                values: &["usageLimitExceeded"],
            }),
            AgentId::Grok => Some(UsageRefusal::Code(-32003)),
            _ => None,
        }
    }

    /// How the adapter says that a turn its agent started on its own has
    /// ended: the agent woke itself with no prompt of Desk's open, as Claude
    /// Code and Grok do when a background command or subagent they did not
    /// wait on ends, and ACP v1 answers no prompt for it. Each adapter that
    /// sends such a turn says its end in a message of its own, measured on
    /// 2026-12-07: claude-agent-acp 0.99.1 ends the cycle at its result,
    /// whose `usage_update` alone carries the session's `cost`, and Grok
    /// ends every turn with `_x.ai/session_notification` `turn_completed`.
    /// An agent with none sends no such turn over ACP: Codex and omp leave
    /// a background end for the next prompt, Antigravity keeps the prompt
    /// open until its background command ends, and Pi runs none; their
    /// unprompted words stay out of every turn ([`crate::session::TurnReader`]).
    pub fn own_turn_end(self) -> Option<OwnTurnEnd> {
        match self.key()? {
            AgentId::ClaudeCode => Some(OwnTurnEnd {
                method: "session/update",
                pointer: "/update/cost",
                value: None,
            }),
            AgentId::Grok => Some(OwnTurnEnd {
                method: "_x.ai/session_notification",
                pointer: "/update/sessionUpdate",
                value: Some("turn_completed"),
            }),
            _ => None,
        }
    }

    /// How the adapter's `tool_call` says that it runs a subagent, for an
    /// agent whose turn can wait on one: the call stays open until the
    /// subagent ends, and the agent's record says nothing of it before
    /// (claude-agent-acp 0.99.1, read from a bot's own room on 2026-12-26).
    /// Codex, Antigravity and Hermes run every subagent beside the turn and
    /// Pi runs none. Grok's calls were not seen on a real run, and omp's name
    /// no tool, so a subagent either waits on is not told.
    pub fn subagent_call(self) -> Option<SubagentCall> {
        match self.key()? {
            AgentId::ClaudeCode => Some(SubagentCall {
                tool: "/_meta/claudeCode/toolName",
                names: &["Agent", "Task"],
                background: "/rawInput/run_in_background",
            }),
            _ => None,
        }
    }

    /// Where a profile's own program (`hide agent profile`'s program, a
    /// wrapper run in the agent's place) goes in this agent's Desk process
    /// (mission-132, a bot's profile): the process itself for an agent
    /// spoken to through its own CLI, else the variable its vendor's adapter
    /// starts the agent's CLI from ([`Pin::cli_variable`]).
    pub fn program_slot(self) -> ProgramSlot {
        match self.pin() {
            Some(pin) => ProgramSlot::Variable(pin.cli_variable),
            None => ProgramSlot::Process,
        }
    }

    /// Whether the agent tells how full its context is in a prompt's
    /// answer ([`crate::context::Usage::of_answer`]) rather than in ACP's
    /// `usage_update`: Grok sends no `usage_update` (grok 1.0.104,
    /// 2026-12-05). Every other agent's answer is not read for it, since
    /// what it carries there (Claude Code's `usage`) sums the turn's calls.
    pub fn context_in_reply(self) -> bool {
        self.key() == Some(AgentId::Grok)
    }

    /// Whether the agent's adapter asks for a command in a text it cut from
    /// the shell line the agent runs ([`crate::permission::Request::run_by`]):
    /// Codex's, codex-acp 2.5.0. Every other agent asks with the line as it
    /// wrote it.
    pub fn cuts_its_shell(self) -> bool {
        self.key() == Some(AgentId::Codex)
    }
}

/// Where a profile's own program takes the agent's place in its Desk
/// process ([`AdapterId::program_slot`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProgramSlot {
    /// The process is the agent's own CLI: the program runs in its place,
    /// its leading words before the CLI's ACP arguments.
    Process,
    /// The adapter starts the agent's CLI from this variable, which names
    /// one file and takes no words before the agent's own.
    Variable(&'static str),
}

/// The profile a Desk process runs with (mission-132), as its machine
/// answered it just before the start (`hide_core::launch::resolve`, the
/// one reading a pane's start takes too): its variables, the account's then
/// its own, and its own program with that program's leading words. None of
/// it is typed into a shell: the process is started with them.
#[derive(Clone, Copy, Debug)]
pub struct ProfileRun<'a> {
    /// The profile's name, which a refusal names.
    pub name: &'a str,
    pub env: &'a [(String, String)],
    pub program: Option<(&'a Path, &'a [String])>,
}

/// A `session_info_update` field that says the running turn failed: the
/// value at `pointer` in the update is `value`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FailedTurnMark {
    pub pointer: &'static str,
    pub value: &'static str,
}

impl FailedTurnMark {
    pub fn marks(self, update: &Value) -> bool {
        update.pointer(self.pointer).and_then(Value::as_str) == Some(self.value)
    }
}

/// How a refused prompt says that the account has no usage left
/// ([`AdapterId::usage_refusal`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UsageRefusal {
    /// The error's `data` has one of the strings `values` at `field`.
    Data {
        field: &'static str,
        values: &'static [&'static str],
    },
    /// The error's code.
    Code(i64),
}

impl UsageRefusal {
    pub fn is(self, error: &crate::rpc::RpcError) -> bool {
        match self {
            Self::Data { field, values } => error
                .data
                .as_ref()
                .and_then(|data| data[field].as_str())
                .is_some_and(|said| values.contains(&said)),
            Self::Code(code) => error.code == code,
        }
    }
}

/// A tool call that runs a subagent ([`AdapterId::subagent_call`]): one of
/// `names` stands at `tool`, and `background` is true for one the agent does
/// not wait on, whose call ends once the subagent started.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SubagentCall {
    pub tool: &'static str,
    pub names: &'static [&'static str],
    pub background: &'static str,
}

impl SubagentCall {
    pub fn runs(self, call: &Value) -> bool {
        call.pointer(self.tool)
            .and_then(Value::as_str)
            .is_some_and(|name| self.names.contains(&name))
    }

    pub fn left(self, call: &Value) -> bool {
        call.pointer(self.background).and_then(Value::as_bool) == Some(true)
    }
}

/// The message that ends a turn the agent started on its own
/// ([`AdapterId::own_turn_end`]): a notification of `method` whose params
/// hold `pointer`, with the string `value` there when one is named.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OwnTurnEnd {
    pub method: &'static str,
    pub pointer: &'static str,
    pub value: Option<&'static str>,
}

impl OwnTurnEnd {
    pub fn ends(self, method: &str, params: &Value) -> bool {
        method == self.method
            && params
                .pointer(self.pointer)
                .is_some_and(|held| match self.value {
                    Some(value) => held.as_str() == Some(value),
                    None => !held.is_null(),
                })
    }
}

/// How the agent `key` speaks ACP, or `None` when Desk does not speak it.
fn route(key: AgentId) -> Option<Route> {
    Some(match key {
        AgentId::ClaudeCode => Route::Package(Pin {
            package: "@agentclientprotocol/claude-agent-acp",
            version: "0.99.1",
            entry: "dist/index.js",
            manifest: include_str!("../../contracts/desk-adapters/claude/package.json"),
            lock: include_str!("../../contracts/desk-adapters/claude/package-lock.json"),
            cli_variable: "CLAUDE_CODE_EXECUTABLE",
            starts_batch_files: false,
        }),
        AgentId::Codex => Route::Package(Pin {
            package: "@agentclientprotocol/codex-acp",
            version: "2.5.0",
            entry: "dist/index.js",
            manifest: include_str!("../../contracts/desk-adapters/codex/package.json"),
            lock: include_str!("../../contracts/desk-adapters/codex/package-lock.json"),
            cli_variable: "CODEX_PATH",
            starts_batch_files: true,
        }),
        AgentId::Pi => Route::Package(Pin {
            package: "pi-acp",
            version: "0.0.34",
            entry: "dist/index.js",
            manifest: include_str!("../../contracts/desk-adapters/pi/package.json"),
            lock: include_str!("../../contracts/desk-adapters/pi/package-lock.json"),
            cli_variable: "PI_ACP_PI_COMMAND",
            starts_batch_files: true,
        }),
        AgentId::Omp => native(&["--mode", "acp"]),
        AgentId::Antigravity => native(&["acp"]),
        AgentId::Grok => native(&["agent", "--no-leader", "stdio"]),
        // Retired: Hide starts no Cursor.
        AgentId::Cursor => return None,
        // Their definition files' `[acp]` add them ([`added_of`]).
        AgentId::Hermes | AgentId::Gjc => return None,
        // Read and not started yet, by a bot either.
        AgentId::OpenCode => return None,
    })
}

fn native(args: &[&str]) -> Route {
    Route::Native(args.iter().map(|arg| (*arg).to_owned()).collect())
}

impl Serialize for AdapterId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// Written as its name alone, whichever kind it is.
impl JsonSchema for AdapterId {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "AdapterId".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        String::json_schema(generator)
    }
}

impl<'de> Deserialize<'de> for AdapterId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Self::named(&name)
            .ok_or_else(|| serde::de::Error::custom(format!("{name:?} is not an agent kind")))
    }
}

/// Where the pieces of one Desk process live.
pub struct Paths<'a> {
    /// For an agent spoken to through its vendor's adapter: the installed
    /// package folder (`node_modules/<package>`) and the account's Node that
    /// runs it.
    pub package: Option<(&'a Path, &'a Path)>,
    /// The agent's own CLI ([`AdapterId::own_cli`]).
    pub own_cli: Option<&'a Path>,
    /// The folder `hide` is in, put first on the process's `PATH`.
    pub hide_dir: &'a Path,
    /// The account's `PATH` as the login shell gives it.
    pub search: Option<&'a OsString>,
    /// The environment a new terminal of the account starts with
    /// (`hide_platform::programs::account_environment`), which an agent the
    /// operator starts in a pane has: a provider key its own configuration
    /// reads (`ANTHROPIC_API_KEY`), its settings
    /// folder (`CODEX_HOME`). A pane's identity and Hide's own variables in
    /// it are left out ([`crate::host::from_account`]), and Desk's own
    /// variables win over it.
    pub account: Option<&'a [(OsString, OsString)]>,
    /// Desk's own folder, which holds the process's working folder.
    pub desk: &'a Path,
    /// The Workspace capability reference the `hide` CLI presents; none for
    /// a process that is never prompted, such as one that only reads the
    /// agent's commands ([`crate::read_ahead`]), so it can act on nothing.
    pub capability: Option<&'a Path>,
    /// The profile the process runs with; none for the built-in default,
    /// which starts as it always has.
    pub profile: Option<ProfileRun<'a>>,
}

/// The program, arguments and environment one Desk process starts with.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// Variables set over what the process keeps from hided: the account's
    /// environment, then Desk's own, each named once.
    pub env: Vec<(OsString, OsString)>,
    pub cwd: PathBuf,
}

/// The name of Desk's working folder under its state folder.
pub const WORK_FOLDER: &str = "work";

/// Desk's working folder: no checkout, so no project's settings or
/// instructions load into the Desk agent.
pub fn work_dir(desk: &Path) -> PathBuf {
    desk.join(WORK_FOLDER)
}

/// How `adapter`'s Desk process starts. Refused when a piece its route needs
/// is not given, or when its profile's own program does not fit its place
/// ([`AdapterId::program_slot`]): never started without the program, which
/// would run in an account or a wrapper the operator did not pick.
/// Set on a seat's process beside its capability: its `hide` commands know
/// they run under a Hide Bot seat, whose reference ends with that seat and
/// has no pane to fall back to (`hided`'s `workspace_cli`). Desk sets it
/// itself; an account's `HIDE_` variables never reach the process
/// (`host::from_account`).
pub const SEAT_VARIABLE: &str = "HIDE_DESK_SEAT";

pub fn launch(adapter: AdapterId, paths: &Paths<'_>) -> Result<Launch, OpenError> {
    // A kind no route is known for starts nothing, by any path.
    let Some(route) = adapter.route() else {
        return Err(OpenError::Refused(format!(
            "{} is not an agent this Hide can talk to. Its definition file may be gone or \
             no longer name [acp].",
            adapter.as_str(),
        )));
    };
    let program = paths.profile.and_then(|profile| profile.program);
    let mut search = OsString::from(paths.hide_dir.as_os_str());
    if let Some(account) = paths.search.filter(|path| !path.is_empty()) {
        search.push(if cfg!(windows) { ";" } else { ":" });
        search.push(account);
    }
    let mut env: Vec<(OsString, OsString)> = vec![("PATH".into(), search.clone())];
    if let Some(capability) = paths.capability {
        env.push(("HIDE_CAP_REF".into(), capability.into()));
        env.push((SEAT_VARIABLE.into(), "1".into()));
    }
    let own_cli = || {
        paths.own_cli.ok_or_else(|| {
            OpenError::Failed(format!(
                "{} is not given",
                adapter.own_cli().unwrap_or_default()
            ))
        })
    };
    if let Route::Package(pin) = &route {
        // The profile's own program in the CLI's place, else the CLI Hide
        // found on the `PATH`, as a pane runs: each judged the one way the
        // adapter can start it.
        let (file, leading, profile) = match (program, paths.profile) {
            (Some((file, leading)), Some(profile)) => (file, leading, Some(profile.name)),
            _ => (own_cli()?, &[][..], None),
        };
        let start = if !leading.is_empty() {
            // Words its machine read before the agent's own (npm's Windows
            // launcher of a script), which no variable carries.
            Start::Direct {
                program: file.to_path_buf(),
                leading: leading.iter().map(OsString::from).collect(),
            }
        } else if pin.starts_batch_files {
            Start::Direct {
                program: file.to_path_buf(),
                leading: Vec::new(),
            }
        } else {
            programs::start(file, &search)
        };
        env.push((
            pin.cli_variable.into(),
            program_of(adapter, start, profile)?.into(),
        ));
    }
    if adapter.key() == Some(AgentId::Codex) {
        // codex-acp starts in a preset of its own, never in what the
        // account's `config.toml` sets; `workspace-write` is the Codex CLI's
        // own default (asks before leaving the workspace or using the
        // network, the operator answering), where codex-acp's default has a
        // model answer instead (docs/INSTALL.md, Desk's Codex).
        env.push(("INITIAL_AGENT_MODE".into(), "workspace-write".into()));
    }
    // The profile's variables, the account's then its own, as its machine
    // answered them: over the account's environment, under Desk's own.
    let profile: Vec<(OsString, OsString)> = paths
        .profile
        .map_or(&[][..], |profile| profile.env)
        .iter()
        .map(|(name, value)| (OsString::from(name), OsString::from(value)))
        .filter(|(name, _)| !env.iter().any(|(own, _)| crate::host::same_name(own, name)))
        .collect();
    let mut account: Vec<(OsString, OsString)> = paths
        .account
        .unwrap_or_default()
        .iter()
        .filter(|(name, _)| {
            crate::host::from_account(name)
                && !env
                    .iter()
                    .chain(&profile)
                    .any(|(own, _)| crate::host::same_name(own, name))
        })
        .cloned()
        .collect();
    account.extend(profile);
    account.extend(env);
    let env = account;
    let (program, args) = match route {
        Route::Package(pin) => {
            let (package, node) = paths.package.ok_or_else(|| {
                OpenError::Failed(format!("{}'s adapter is not installed", adapter.label()))
            })?;
            (node.to_path_buf(), vec![package.join(pin.entry).into()])
        }
        Route::Native(args) => {
            let args = args.into_iter().map(OsString::from);
            match program {
                Some((file, leading)) => (
                    file.to_path_buf(),
                    leading.iter().map(OsString::from).chain(args).collect(),
                ),
                // One of the catalog's agents starts as it always has, the
                // file Hide found, each measured on every system.
                None if adapter.key().is_some() => (own_cli()?.to_path_buf(), args.collect()),
                // An added agent's program is whatever its file names, and
                // npm puts a Windows batch file on the `PATH` for one: read
                // as the program it runs, so each word reaches it whole. A
                // batch file Hide cannot read (pnpm's and Yarn's launchers)
                // is refused as it is for every agent ([`launcher_refused`]).
                None => match programs::start(own_cli()?, &search) {
                    Start::Direct { program, leading } => {
                        (program, leading.into_iter().chain(args).collect())
                    }
                    Start::Batch => return Err(launcher_refused(adapter, None)),
                },
            }
        }
    };
    Ok(Launch {
        program,
        args,
        env,
        cwd: work_dir(paths.desk),
    })
}

/// The program to name in the variable of `adapter`'s vendor adapter, from
/// how its CLI, or the profile `profile`'s own program, starts
/// ([`programs::start`]): npm's launcher of a native program read as that
/// program, anything that takes its arguments itself as it is. A start with
/// words before the agent's own, or a Windows batch file Hide could not read
/// (pnpm's and Yarn's launchers), is refused, the same for every agent.
fn program_of(
    adapter: AdapterId,
    start: Start,
    profile: Option<&str>,
) -> Result<PathBuf, OpenError> {
    match start {
        Start::Direct { program, leading } if leading.is_empty() => Ok(program),
        _ => Err(launcher_refused(adapter, profile)),
    }
}

/// The refusal of a program Hide Bot cannot start `adapter` through, its own
/// or the profile `profile`'s: the one answer for every agent, the catalog's
/// and an added one alike.
fn launcher_refused(adapter: AdapterId, profile: Option<&str>) -> OpenError {
    OpenError::Refused(match profile {
        None => format!(
            "{} was found, but it was installed in a way Hide Bot cannot start (such as a \
             pnpm or Yarn launcher). Install it with its official installer.",
            adapter.label(),
        ),
        Some(profile) => format!(
            "The profile {profile}'s program is a launcher Hide Bot cannot start {} through \
             (such as a pnpm or Yarn launcher). Give the profile a program that is not a launcher.",
            adapter.label(),
        ),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    /// The agents this crate's tests add to Desk's. The table is one per
    /// process ([`replace_added`]), so a test installs only through this:
    /// one fixed set, once, which no test replaces or clears. `echo` is an
    /// operator's file beside the built-in ones.
    pub(crate) fn with_an_added_agent() -> AdapterId {
        static INSTALLED: LazyLock<()> = LazyLock::new(|| {
            let catalog = definition::Catalog::read(vec![definition::UserFile::Text {
                name: "echo.toml".to_owned(),
                text: "schema = 1\nid = \"echo\"\nname = \"Echo Agent\"\nexecutables = [\"echo-agent\"]\nhooks = \"none\"\n[acp]\nrun = [\"echo-agent\", \"--acp\", \"stdio\"]\n".to_owned(),
            }]);
            assert_eq!(catalog.rejected, []);
            replace_added(&catalog.definitions);
        });
        *INSTALLED;
        AdapterId::named("echo").unwrap()
    }

    /// ADR 0068: the agents whose own hooks give a session Memory, so a
    /// seat's bot's Memory comes there and not in its first message: every
    /// catalog agent that declares Memory; Grok declares none, and an agent a
    /// definition file adds runs no Hide hook.
    #[test]
    fn the_agents_whose_hooks_give_memory_are_the_catalog_s_that_declare_it() {
        for (adapter, by_hooks) in [
            (AdapterId::CLAUDE, true),
            (AdapterId::CODEX, true),
            (AdapterId::PI, true),
            (AdapterId::OMP, true),
            (AdapterId::ANTIGRAVITY, true),
            (AdapterId::GROK, false),
            (with_an_added_agent(), false),
        ] {
            assert_eq!(adapter.memory_by_hooks(), by_hooks, "{}", adapter.as_str());
        }
        assert_eq!(
            AdapterId::builtins().count(),
            6,
            "a new agent takes its row above"
        );
    }

    /// A thread that keeps a table of its own hands a read to no other
    /// thread, and reads the process's again once it lets go: with one
    /// table, a test of the core that handed in a read under `cargo test`
    /// left its agent on the bar of every test after it in the process.
    #[test]
    fn a_threads_own_added_agents_are_no_other_threads_and_end_when_dropped() {
        // A name no other test of this crate hands in.
        let probe = AdapterId::named("own-table-probe").unwrap();
        let read = definition::Catalog::read(vec![definition::UserFile::Text {
            name: "own-table-probe.toml".to_owned(),
            text: "schema = 1\nid = \"own-table-probe\"\nname = \"Probe\"\nexecutables = [\"probe\"]\nhooks = \"none\"\n[acp]\nrun = [\"probe\", \"acp\"]\n".to_owned(),
        }]);
        assert_eq!(read.rejected, []);
        let elsewhere = || std::thread::spawn(move || probe.listed()).join().unwrap();

        let own = own_added();
        // The built-in files' until a read, whatever the process holds.
        let before: Vec<AdapterId> = AdapterId::all().collect();
        assert_eq!(before.last().map(|agent| agent.as_str()), Some("hermes"));
        let moved = replace_added(&read.definitions);
        assert_eq!((moved.started, moved.words), (vec![probe], true));
        assert_eq!(probe.label(), "Probe");
        assert_eq!(AdapterId::all().last(), Some(probe));
        assert!(!elsewhere());

        drop(own);
        assert!(!probe.listed());
        // And the next one on this thread starts from the built-in files'.
        let _own = own_added();
        assert_eq!(AdapterId::all().collect::<Vec<_>>(), before);
    }

    #[test]
    fn desk_speaks_with_every_agent_the_catalog_can_start_by_its_engine_kind() {
        let names: Vec<String> = AdapterId::all()
            .map(|adapter| adapter.as_str().to_owned())
            .collect();
        // The catalog's, in its order, before any a definition file adds.
        assert_eq!(names[..6], ["claude", "codex", "grok", "pi", "omp", "agy"]);
        for adapter in AdapterId::all() {
            assert!(!adapter.login_command().is_empty(), "{adapter:?}");
            assert_eq!(AdapterId::parse(adapter.as_str()), Some(adapter));
            assert_eq!(
                serde_json::to_value(adapter).unwrap(),
                json!(adapter.as_str())
            );
        }
        // A value an earlier Desk stored still reads.
        assert_eq!(
            serde_json::from_value::<AdapterId>(json!("claude")).unwrap(),
            AdapterId::CLAUDE
        );
    }

    /// A kind this Hide does not talk to (one it stopped supporting, one a
    /// newer build or a removed definition file named) is kept as written
    /// wherever it is read, and is no agent to pick or start.
    #[test]
    fn a_kind_desk_does_not_speak_with_reads_and_writes_back_as_written_and_starts_nothing() {
        for unknown in ["cursor", "opencode", "an-agent-from-later"] {
            let read: AdapterId = serde_json::from_value(json!(unknown)).unwrap();
            assert_eq!(serde_json::to_value(read).unwrap(), json!(unknown));
            assert_eq!(read.as_str(), unknown);
            assert_eq!(read.label(), unknown);
            assert!(!read.listed(), "{unknown}");
            assert_eq!(AdapterId::parse(unknown), None);
            assert!(!AdapterId::all().any(|adapter| adapter == read));
            assert!(read.route().is_none() && read.own_cli().is_none());
            assert_eq!(read.login_command(), "");
            let refused = launch(
                read,
                &Paths {
                    own_cli: Some(Path::new("/opt/bin/own")),
                    ..paths(Path::new("/state/desk"), None)
                },
            );
            assert!(
                matches!(&refused, Err(OpenError::Refused(why)) if why.contains(unknown)),
                "{refused:?}"
            );
        }
        // Text that is no kind at all is refused where it is read.
        for text in ["", "Claude", "a b", "-x", &"x".repeat(33)] {
            assert!(
                serde_json::from_value::<AdapterId>(json!(text)).is_err(),
                "{text:?}"
            );
        }
        // The longest kind a definition may have is held whole.
        let longest = "x".repeat(32);
        assert_eq!(AdapterId::named(&longest).unwrap().as_str(), longest);
    }

    /// The built-in files' `[acp]` and the operator's alike: such an agent
    /// is Desk's after the catalog's, speaks through its own program with
    /// the words its file names, and has none of what Hide declares for the
    /// catalog's agents.
    #[test]
    fn an_agent_whose_definition_names_acp_is_desk_s_and_starts_its_own_program() {
        let echo = with_an_added_agent();
        let hermes = AdapterId::parse("hermes").expect("hermes.toml names [acp]");
        let names: Vec<String> = AdapterId::all()
            .map(|adapter| adapter.as_str().to_owned())
            .collect();
        assert_eq!(
            names,
            [
                "claude", "codex", "grok", "pi", "omp", "agy", "gjc", "hermes", "echo"
            ]
        );
        assert_eq!(hermes.label(), "Hermes");
        assert_eq!(hermes.own_cli().as_deref(), Some("hermes"));
        assert_eq!(echo.label(), "Echo Agent");
        assert_eq!(echo.definition_id(), "echo");
        assert_eq!(echo.own_cli().as_deref(), Some("echo-agent"));
        // No `[sign_in]`: it signs in where it runs.
        assert_eq!(echo.login_command(), "echo-agent");
        assert!(echo.pin().is_none() && echo.key().is_none() && echo.catalog().is_none());
        assert_eq!(echo.program_slot(), ProgramSlot::Process);
        assert_eq!(echo.failed_turn_mark(), None);
        assert_eq!(echo.own_turn_end(), None);
        assert!(!echo.context_in_reply());
        assert!(echo.left_out().is_empty());

        let desk = Path::new("/state/desk");
        let started = launch(
            echo,
            &Paths {
                own_cli: Some(Path::new("/opt/bin/echo-agent")),
                ..paths(desk, None)
            },
        )
        .unwrap();
        assert_eq!(started.program, Path::new("/opt/bin/echo-agent"));
        assert_eq!(started.args, ["--acp", "stdio"]);
        assert_eq!(
            launch(hermes, &paths(desk, None)),
            Err(OpenError::Failed("hermes is not given".to_owned()))
        );
        // A profile's own program runs in its place, its words first.
        let leading = vec!["/npm/echo.js".to_owned()];
        let wrapped = launch(
            echo,
            &Paths {
                own_cli: Some(Path::new("/opt/bin/echo-agent")),
                profile: Some(ProfileRun {
                    name: "work",
                    env: &[],
                    program: Some((Path::new("/usr/local/bin/node"), &leading)),
                }),
                ..paths(desk, None)
            },
        )
        .unwrap();
        assert_eq!(wrapped.program, Path::new("/usr/local/bin/node"));
        assert_eq!(wrapped.args, ["/npm/echo.js", "--acp", "stdio"]);
    }

    /// Hide Bot speaks with every agent the catalog has, each by one way: the
    /// route declared here, which no file can move, or its definition file's
    /// `[acp]`. One a bot ran on by its file before the catalog had it stays
    /// the same agent to that bot once it has a row.
    #[test]
    fn every_agent_of_the_catalog_is_one_a_bot_speaks_with_by_one_way() {
        let mut wrong = Vec::new();
        for row in ADAPTERS.iter() {
            let id = row.id;
            let run = definition::builtin(id).unwrap().acp_run.as_deref();
            match (route(row.key), run) {
                (None, None) => wrong.push(format!(
                    "{id}: no bot can run on it. Name its ACP server in \
                     hide-agent-adapter/agents/{id}.toml, `[acp] run`; `route` \
                     (hide-desk/src/adapter.rs) is for the agents a phone page of 1.4.3 knows, \
                     which stops at any other in the list it takes them from"
                )),
                (Some(_), Some(_)) => wrong.push(format!(
                    "{id}: two ways to its ACP server. Keep `[acp]` in \
                     hide-agent-adapter/agents/{id}.toml when a bot ran on it by that file, \
                     else its arm in `route` (hide-desk/src/adapter.rs)"
                )),
                (Some(_), None) => {}
                (None, Some(run)) => {
                    let agent = AdapterId::parse(id);
                    let program = agent.and_then(AdapterId::own_cli);
                    if agent.is_none_or(|agent| agent.key().is_some())
                        || program.as_deref() != run.first().map(String::as_str)
                    {
                        wrong.push(format!(
                            "{id}: its file names `[acp]` and Hide Bot no longer offers it, so a \
                             bot that ran on it has lost its agent. `added_of` \
                             (hide-desk/src/adapter.rs) keeps such an agent although the catalog \
                             has a row for it"
                        ));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// npm puts a Windows batch file on the `PATH` for a CLI it installs:
    /// an added agent's is read as the program it runs, so each word reaches
    /// that program whole, and a batch file Hide cannot read is refused in
    /// the words every agent's is. The launcher is the platform layer's own fixture
    /// (`hide-platform/tests/it/launchers.rs`), whose reading that test owns.
    #[test]
    fn an_added_agent_s_npm_launcher_on_windows_starts_the_program_it_runs() {
        let echo = with_an_added_agent();
        let root = tempfile::tempdir().unwrap();
        let modules = root.path().join("node_modules");
        let package = modules.join("@openai").join("codex");
        std::fs::create_dir_all(package.join("bin")).unwrap();
        std::fs::write(
            package.join("package.json"),
            r#"{"name":"@openai/codex","bin":{"codex":"bin/codex.js"}}"#,
        )
        .unwrap();
        let script = package.join("bin").join("codex.js");
        std::fs::write(&script, "#!/usr/bin/env node\n").unwrap();
        let bin = modules.join(".bin");
        std::fs::create_dir_all(&bin).unwrap();
        let launcher = bin.join("codex.cmd");
        std::fs::write(
            &launcher,
            include_str!("../../hide-platform/tests/fixtures/launchers/npm-script.cmd"),
        )
        .unwrap();
        let unread = bin.join("other.cmd");
        std::fs::write(&unread, "@echo off\r\n\"C:\\tools\\other.exe\" %*\r\n").unwrap();
        let nodes = root.path().join("nodejs");
        std::fs::create_dir_all(&nodes).unwrap();
        std::fs::write(nodes.join("node.exe"), "").unwrap();
        let search = std::env::join_paths([&bin, &nodes]).unwrap();
        let started = |cli: &Path| {
            launch(
                echo,
                &Paths {
                    own_cli: Some(cli),
                    ..paths(root.path(), Some(&search))
                },
            )
        };
        let read = started(&launcher).unwrap();
        if cfg!(windows) {
            // Node with the launcher's script, before the agent's own words.
            assert_eq!(read.program, nodes.join("node.exe"));
            assert_eq!(
                read.args,
                [
                    script.into_os_string(),
                    OsString::from("--acp"),
                    OsString::from("stdio")
                ]
            );
        } else {
            assert_eq!(read.program, launcher);
            assert_eq!(read.args, ["--acp", "stdio"]);
        }
        if cfg!(windows) {
            let Err(OpenError::Refused(why)) = started(&unread) else {
                panic!("a launcher Hide cannot read was started");
            };
            assert!(
                why.starts_with("Echo Agent was found, but it was installed in a way"),
                "{why}"
            );
        } else {
            // Off Windows a `.cmd` name is a program like any other.
            let kept = started(&unread).unwrap();
            assert_eq!(kept.program, unread);
            assert_eq!(kept.args, ["--acp", "stdio"]);
        }
    }

    #[test]
    fn each_pin_names_its_package_at_the_locked_version_and_integrity() {
        for (adapter, pin) in AdapterId::all().filter_map(|adapter| Some((adapter, adapter.pin()?)))
        {
            let manifest: Value = serde_json::from_str(pin.manifest).unwrap();
            assert_eq!(
                manifest["dependencies"][pin.package], pin.version,
                "{adapter:?}"
            );
            let lock: Value = serde_json::from_str(pin.lock).unwrap();
            let entry = &lock["packages"][format!("node_modules/{}", pin.package)];
            assert_eq!(entry["version"], pin.version, "{adapter:?}");
            assert!(
                entry["integrity"].as_str().unwrap().starts_with("sha512-"),
                "{adapter:?}"
            );
            // Every package npm installs is pinned by its integrity.
            for (path, package) in lock["packages"].as_object().unwrap() {
                if !path.is_empty() && package.get("link").is_none() {
                    assert!(package.get("integrity").is_some(), "{adapter:?} {path}");
                }
            }
        }
    }

    fn paths<'a>(desk: &'a Path, account: Option<&'a OsString>) -> Paths<'a> {
        Paths {
            package: None,
            own_cli: None,
            hide_dir: Path::new("/Applications/hide.app/Contents/Resources"),
            search: account,
            account: None,
            desk,
            capability: Some(Path::new("/state/pane-capabilities/desk.json")),
            profile: None,
        }
    }

    fn value(launch: &Launch, key: &str) -> Option<OsString> {
        launch
            .env
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
    }

    #[test]
    fn hide_comes_first_on_the_path_and_pi_acp_starts_the_pi_hide_found() {
        let desk = Path::new("/state/desk");
        let account = OsString::from("/usr/bin:/bin");
        let package = Path::new("/a/node_modules/pi-acp");
        let launch = launch(
            AdapterId::PI,
            &Paths {
                package: Some((package, Path::new("/usr/local/bin/node"))),
                own_cli: Some(Path::new("/usr/local/bin/pi")),
                ..paths(desk, Some(&account))
            },
        )
        .unwrap();
        let separator = if cfg!(windows) { ";" } else { ":" };
        assert_eq!(
            value(&launch, "PATH").unwrap(),
            OsString::from(format!(
                "/Applications/hide.app/Contents/Resources{separator}/usr/bin:/bin"
            ))
        );
        assert!(value(&launch, "HERDR_PANE_ID").is_none());
        assert_eq!(
            value(&launch, "PI_ACP_PI_COMMAND").unwrap(),
            OsString::from("/usr/local/bin/pi")
        );
        assert_eq!(launch.cwd, desk.join("work"));
        assert_eq!(launch.program, Path::new("/usr/local/bin/node"));
        assert_eq!(
            launch.args,
            vec![OsString::from(package.join("dist/index.js"))]
        );
    }

    /// D-92: nothing Desk adds makes an agent ask, so each starts as the
    /// operator's terminal starts it, with the account's own settings.
    #[test]
    fn every_agent_starts_with_the_account_s_settings_and_codex_in_its_cli_default() {
        let desk = Path::new("/state/desk");
        let account = [
            (
                OsString::from("CODEX_HOME"),
                OsString::from("/home/me/.codex"),
            ),
            (OsString::from("HIDE_PANE_ID"), OsString::from("p1")),
        ];
        for (adapter, cli, args) in [
            (AdapterId::OMP, "/opt/bin/omp", &["--mode", "acp"][..]),
            (AdapterId::ANTIGRAVITY, "/opt/bin/agy", &["acp"][..]),
            (
                AdapterId::GROK,
                "/opt/bin/grok",
                &["agent", "--no-leader", "stdio"][..],
            ),
        ] {
            let launched = launch(
                adapter,
                &Paths {
                    own_cli: Some(Path::new(cli)),
                    account: Some(&account),
                    ..paths(desk, None)
                },
            )
            .unwrap();
            assert_eq!(launched.program, Path::new(cli), "{adapter:?}");
            assert_eq!(launched.args, args, "{adapter:?}");
            let names: Vec<&OsString> = launched.env.iter().map(|(name, _)| name).collect();
            assert_eq!(
                names,
                ["CODEX_HOME", "PATH", "HIDE_CAP_REF", SEAT_VARIABLE],
                "{adapter:?}"
            );
        }
        let codex = launch(
            AdapterId::CODEX,
            &Paths {
                own_cli: Some(Path::new("/opt/bin/codex")),
                package: Some((
                    Path::new("/a/node_modules/@agentclientprotocol/codex-acp"),
                    Path::new("/usr/local/bin/node"),
                )),
                account: Some(&account),
                ..paths(desk, None)
            },
        )
        .unwrap();
        assert_eq!(
            value(&codex, "CODEX_HOME").unwrap(),
            OsString::from("/home/me/.codex")
        );
        assert_eq!(
            value(&codex, "INITIAL_AGENT_MODE").unwrap(),
            OsString::from("workspace-write")
        );

        // Without its CLI the agent does not start.
        assert!(launch(AdapterId::ANTIGRAVITY, &paths(desk, None)).is_err());
    }

    /// A vendor's adapter carries a CLI of its own, or finds one itself,
    /// which can be older than the operator's and refuse a model theirs
    /// answers with (#3618).
    #[test]
    fn every_adapter_package_starts_the_cli_hide_found_never_one_of_its_own() {
        let desk = Path::new("/state/desk");
        let started = [
            (AdapterId::CLAUDE, "claude", "CLAUDE_CODE_EXECUTABLE"),
            (AdapterId::CODEX, "codex", "CODEX_PATH"),
            (AdapterId::PI, "pi", "PI_ACP_PI_COMMAND"),
        ];
        let packages: Vec<AdapterId> = AdapterId::all()
            .filter(|adapter| adapter.pin().is_some())
            .collect();
        assert_eq!(packages, started.map(|(adapter, ..)| adapter));
        for (adapter, cli, variable) in started {
            let account = [(OsString::from(variable), OsString::from("/elsewhere/cli"))];
            let paths = || Paths {
                package: Some((Path::new("/a/package"), Path::new("/usr/local/bin/node"))),
                account: Some(&account),
                ..paths(desk, None)
            };
            assert_eq!(adapter.own_cli().as_deref(), Some(cli));
            let found = Path::new("/opt/bin").join(cli);
            let launched = launch(
                adapter,
                &Paths {
                    own_cli: Some(&found),
                    ..paths()
                },
            )
            .unwrap();
            // The one a pane runs, whatever the account's variable says.
            let named: Vec<&OsString> = launched
                .env
                .iter()
                .filter(|(name, _)| name == variable)
                .map(|(_, value)| value)
                .collect();
            assert_eq!(named, [found.as_os_str()], "{adapter:?}");

            // Without it the agent does not start, rather than run another.
            assert_eq!(
                launch(adapter, &paths()),
                Err(OpenError::Failed(format!("{cli} is not given"))),
                "{adapter:?}"
            );
        }
    }

    /// Windows finds an npm or pnpm install as its `.cmd` launcher, which
    /// codex-acp and pi-acp start through the command shell and Claude
    /// Code's SDK cannot start at all; a profile's own program that is one
    /// is judged the same way as the CLI Hide found.
    #[test]
    fn a_launcher_hide_cannot_read_is_refused_only_where_the_adapter_cannot_start_it() {
        let root = tempfile::tempdir().unwrap();
        let launcher = root.path().join("cli.cmd");
        std::fs::write(&launcher, "@echo off\r\n").unwrap();
        let found = Path::new("/opt/bin/own");
        for (adapter, refused_on_windows) in [
            (AdapterId::CLAUDE, true),
            (AdapterId::CODEX, false),
            (AdapterId::PI, false),
        ] {
            let started = |own_cli: &Path, program: Option<(&Path, &[String])>| {
                launch(
                    adapter,
                    &Paths {
                        package: Some((Path::new("/a/package"), Path::new("/usr/local/bin/node"))),
                        own_cli: Some(own_cli),
                        profile: program.map(|program| ProfileRun {
                            name: "work",
                            env: &[],
                            program: Some(program),
                        }),
                        ..paths(root.path(), None)
                    },
                )
            };
            for launched in [
                started(&launcher, None),
                started(found, Some((&launcher, &[]))),
            ] {
                assert_eq!(
                    launched.is_err(),
                    cfg!(windows) && refused_on_windows,
                    "{adapter:?} {launched:?}"
                );
            }
        }
    }

    /// A Windows launcher the adapter cannot start was found, so the refusal
    /// says that and what to do, not that the CLI is missing.
    #[test]
    fn a_cli_installed_in_a_way_the_adapter_cannot_start_is_refused_with_why_and_the_fix() {
        let exe = PathBuf::from("/opt/claude.exe");
        let direct = |leading: &[&str]| Start::Direct {
            program: exe.clone(),
            leading: leading.iter().map(OsString::from).collect(),
        };
        // npm's launcher of a native program is read as that program.
        assert_eq!(
            program_of(AdapterId::CLAUDE, direct(&[]), None),
            Ok(exe.clone())
        );
        assert_eq!(
            program_of(AdapterId::CLAUDE, direct(&[]), Some("work")),
            Ok(exe.clone())
        );
        // A batch file nobody read, as pnpm's and Yarn's launchers are, and
        // a launcher that runs a script through another program: npm may
        // write either, so the fix named is the official installer alone.
        for unstartable in [Start::Batch, direct(&["/opt/cli.js"])] {
            assert_eq!(
                program_of(AdapterId::CLAUDE, unstartable.clone(), None),
                Err(OpenError::Refused(
                    "Claude Code was found, but it was installed in a way Hide Bot cannot \
                     start (such as a pnpm or Yarn launcher). Install it with its official \
                     installer."
                        .to_owned()
                ))
            );
            assert_eq!(
                program_of(AdapterId::CLAUDE, unstartable, Some("work")),
                Err(OpenError::Refused(
                    "The profile work's program is a launcher Hide Bot cannot start Claude \
                     Code through (such as a pnpm or Yarn launcher). Give the profile a program \
                     that is not a launcher."
                        .to_owned()
                ))
            );
        }
    }

    /// mission-132: a bot's profile reaches its process as a pane's start
    /// takes it, its variables over the account's and under Desk's own, and
    /// its program in the agent's place: the process itself, or the CLI the
    /// vendor's adapter starts (Codex's included, #3618).
    #[test]
    fn a_profile_s_variables_and_program_reach_every_agent_s_process_or_refuse_it() {
        let desk = Path::new("/state/desk");
        let account = [
            (
                OsString::from("CLAUDE_CONFIG_DIR"),
                OsString::from("/home/me/.claude"),
            ),
            (OsString::from("LANG"), OsString::from("C")),
        ];
        let env = [
            ("CLAUDE_CONFIG_DIR".to_owned(), "/accounts/work".to_owned()),
            ("CODEX_HOME".to_owned(), "/accounts/work-codex".to_owned()),
            ("PATH".to_owned(), "/profile/bin".to_owned()),
        ];
        let wrapper = Path::new("/opt/wrap/agent-work");
        let profile = |program: Option<(&'static Path, &'static [String])>| ProfileRun {
            name: "work",
            env: &env,
            program,
        };
        let package = Path::new("/a/node_modules/adapter");
        let node = Path::new("/usr/local/bin/node");
        for adapter in AdapterId::all() {
            let started = |program: Option<(&'static Path, &'static [String])>| {
                launch(
                    adapter,
                    &Paths {
                        package: Some((package, node)),
                        own_cli: Some(Path::new("/opt/bin/own")),
                        account: Some(&account),
                        profile: Some(profile(program)),
                        ..paths(desk, None)
                    },
                )
            };
            // Its variables win over the account's; Desk's own `PATH` wins
            // over the profile's.
            let plain = started(None).unwrap();
            assert_eq!(
                value(&plain, "CLAUDE_CONFIG_DIR").unwrap(),
                OsString::from("/accounts/work"),
                "{adapter:?}"
            );
            assert_eq!(
                value(&plain, "CODEX_HOME").unwrap(),
                OsString::from("/accounts/work-codex"),
                "{adapter:?}"
            );
            assert_eq!(value(&plain, "LANG").unwrap(), OsString::from("C"));
            assert!(
                value(&plain, "PATH")
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("/Applications/hide.app"),
                "{adapter:?}"
            );
            assert_eq!(
                plain.env.iter().filter(|(name, _)| name == "PATH").count(),
                1
            );
            let wrapped = started(Some((wrapper, &[])));
            match adapter.program_slot() {
                ProgramSlot::Process => {
                    let wrapped = wrapped.unwrap();
                    assert_eq!(wrapped.program, wrapper, "{adapter:?}");
                    assert_eq!(wrapped.args, plain.args, "{adapter:?}");
                }
                ProgramSlot::Variable(name) => {
                    let wrapped = wrapped.unwrap();
                    assert_eq!(wrapped.program, node, "{adapter:?}");
                    assert_eq!(
                        value(&wrapped, name).unwrap(),
                        OsString::from(wrapper),
                        "{adapter:?}"
                    );
                }
            }
        }
        assert_eq!(
            AdapterId::CODEX.program_slot(),
            ProgramSlot::Variable("CODEX_PATH")
        );
        assert_eq!(
            AdapterId::CLAUDE.program_slot(),
            ProgramSlot::Variable("CLAUDE_CODE_EXECUTABLE")
        );

        // A program that needs words before the agent's (npm's launcher on
        // Windows) runs in a native CLI's place with them, and is refused
        // where only a variable naming one file takes it.
        let leading = vec!["/npm/pi-work.js".to_owned()];
        let with_words = |adapter| {
            launch(
                adapter,
                &Paths {
                    package: Some((package, node)),
                    own_cli: Some(Path::new("/opt/bin/own")),
                    profile: Some(ProfileRun {
                        name: "work",
                        env: &[],
                        program: Some((node, &leading)),
                    }),
                    ..paths(desk, None)
                },
            )
        };
        let omp = with_words(AdapterId::OMP).unwrap();
        assert_eq!(omp.program, node);
        assert_eq!(omp.args, ["/npm/pi-work.js", "--mode", "acp"]);
        assert!(with_words(AdapterId::PI).is_err());
        assert!(with_words(AdapterId::CLAUDE).is_err());
    }
}

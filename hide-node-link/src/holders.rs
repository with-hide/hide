//! What a node's pane holders do for the core's own engine (PRD
//! engine-bundle-3-core-owns D-3, D-5): start a pane's holder, end it, read
//! it, list its processes and type into it.
//!
//! The core decides which panes exist and where; the node keeps their
//! programs. The core's engine asks the node through [`PaneHolders`] and
//! never names a holder record, socket or protocol. This machine's node
//! answers it in the daemon's own process; a device's node answers it once
//! its link carries the calls (the device bundle).

/// The variable a pane's processes name their pane by, which the node sets
/// in every pane it starts and the CLI, the hook helper and the agent
/// plugins read first (PRD engine-bundle-3-core-owns D-9).
pub use hide_agent_hooks::pane::HIDE_PANE_ID as PANE_ID_VARIABLE;

use serde::{Deserialize, Serialize};

/// The code a node refuses a pane's start with while its state folder holds
/// the most pane holders it keeps (`hide_kit::panes::HOLDER_CAP`); the core
/// answers a spawn refused this way with the same code.
pub const HOLDER_CAP_REFUSAL: &str = "holder_cap";

/// [`PaneHolders::proof`]'s refusal of a pane whose holder has not yet
/// written that its program runs: the same ask succeeds once it has.
pub const PANE_STARTING: &str = "pane_starting";

/// [`PaneHolders::proof`]'s refusal of a pane whose program no longer runs,
/// or is closing.
pub const PANE_NOT_RUNNING: &str = "pane_not_running";

/// How long a process that runs in a pane and asks for it waits for that
/// pane's start to settle ([`PaneHolders::proof_once_started`]). The holder
/// writes that its program runs right after starting it, so the window a
/// program that calls `hide` at once can meet is far shorter. Every hook
/// asks through this proof, so the wait stays well under the shortest budget
/// a hook gives its call (`hide-agent-hooks`' `MEMORY_BUDGET`, 1.25 s): a
/// pane whose holder never writes that its program runs costs a call this
/// much, not the start's own limit.
pub const PROOF_START_WAIT: std::time::Duration = std::time::Duration::from_millis(500);

/// One pane to start, under the id the core chose for it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HolderStart {
    /// The pane's id, which is the start's key: the same id asked again
    /// with the same command answers the pane that runs.
    pub pane: String,
    /// The program and its arguments, or the node's interactive shell when
    /// `None`.
    pub program: Option<Vec<String>>,
    /// The folder the program starts in, in the wire spelling
    /// (`hide_platform::path`), which the node turns into its own.
    pub cwd: String,
    /// Variables added to the program's environment.
    pub env: Vec<(String, String)>,
    /// The size the pane starts at, before any screen draws it.
    pub rows: u16,
    pub cols: u16,
    /// One line the pane shows before its shell's first output, such as why
    /// a restored pane opened somewhere else; only a pane started with no
    /// program takes one.
    pub notice: Option<String>,
}

/// A creation request within the recovered node connection, never reused.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HolderRequest {
    pub owner: u64,
    pub number: u64,
}

/// A start's durable identity, computed before shell setup. No command or
/// environment is stored in a pane record.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HolderIntent {
    pub pane: String,
    pub digest: String,
    pub cwd: String,
}

impl HolderStart {
    pub fn intent(&self) -> Result<HolderIntent, HolderError> {
        use sha2::{Digest, Sha256};
        let bytes = serde_json::to_vec(self).map_err(|error| HolderError::Refused {
            code: "invalid_start".to_owned(),
            message: error.to_string(),
        })?;
        Ok(HolderIntent {
            pane: self.pane.clone(),
            cwd: self.cwd.clone(),
            digest: format!("{:x}", Sha256::digest(bytes)),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HolderReservation {
    pub incarnation: u64,
}

/// What [`PaneHolders::renew`] found and did to a pane's holder
/// (with-hide/hide-private#646), each answer one the pane can be used on:
/// a holder its record names runs it, and which one is said. An outcome
/// after which no holder runs it, or nobody knows which, is an error
/// ([`RENEWAL_PANE_CLOSED`], [`RENEWAL_BUSY`], [`RENEWAL_LOST`],
/// [`RENEWAL_UNSETTLED`], or the node's answer lost on the way), and
/// nothing is typed into the pane on it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "renewal", rename_all = "snake_case")]
pub enum HolderRenewal {
    /// The pane's holder already runs from this build's version folder.
    Current,
    /// The pane's holder, its shell alone in it, was ended and the pane
    /// started again under its own id from this build's folder, replacing
    /// the earlier start's incarnation.
    Renewed {
        /// The version folder the earlier holder ran from.
        from: String,
        /// The version folder the pane runs from now.
        to: String,
    },
    /// The pane was not renewed and the earlier holder its record names
    /// runs it, untouched. `code` says why (`pane_busy` while anything but
    /// its shell runs in it, `pane_awake` while its agent is not asleep).
    Kept { code: String, message: String },
}

/// The refusal [`PaneHolders::renew`] answers when the pane's record is
/// closed or gone by the time its turn comes: nothing runs it to wake in.
pub const RENEWAL_PANE_CLOSED: &str = "holder_renewal_pane_closed";

/// The refusal [`PaneHolders::renew`] answers when another change of the
/// pane's holder kept its turn past the renewal's wait: what runs the pane
/// is not known to this call.
pub const RENEWAL_BUSY: &str = "holder_renewal_busy";

/// The refusal [`PaneHolders::renew`] answers when the earlier holder ended
/// and the pane's new one did not start: no holder runs the pane, as a pane
/// a restore could not start.
pub const RENEWAL_LOST: &str = "holder_renewal_lost";

/// The refusal [`PaneHolders::renew`] answers when the earlier holder was
/// asked to end and what runs the pane then is not known (the close did not
/// finish, or the new holder's start could not be confirmed): the node's
/// next reconcile settles its record, and the pane is used as one a restore
/// could not start, nothing typed into it.
pub const RENEWAL_UNSETTLED: &str = "holder_renewal_unsettled";

/// An interrupted existence record whose original process is gone. The
/// replacement must consume this exact incarnation under the same pane ID.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RecoverablePane {
    pub pane: String,
    /// Legacy records have no recovery folder; only a saved layout can
    /// supply their place and folder.
    pub cwd: Option<String>,
    pub incarnation: u64,
}

/// Told the id of a pane whose program exited on its own, or that its node
/// ended for a close its engine did not ask for
/// ([`PaneHolders::watch_ends`]).
pub type PaneEnded = std::sync::Arc<dyn Fn(&str) + Send + Sync>;

/// What a node found of its panes' holders when it started (PRD
/// engine-bundle-3-core-owns D-7), under the core's pane ids, every pane it
/// holds a record of in exactly one list.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct HolderRecovery {
    pub owner: u64,
    /// The highest request number `owner` has issued or admitted when the
    /// recovery is asked for. A node that outlives its links (a guest's)
    /// keeps one owner across them, and the numbers up to this one are
    /// taken, so a link numbers its requests after it. An older node sends
    /// none.
    #[serde(default)]
    pub last_request: u64,
    /// Panes that finished while no node ran: their program exited or a node
    /// ended them, so they close, as a pane whose program exits closes.
    pub closed: Vec<String>,
    /// Those of `closed` whose program ended with no node asking for it, each
    /// with the record a restart of it replaces. The pane of an agent is not
    /// finished by that: with no node there nobody could type `exit`, so
    /// whatever ended its shell cut the agent. No exit code says it: Windows
    /// has no signal, only a code a program could have given itself, and some
    /// Unix shells answer a hangup with one. An older node names none.
    #[serde(default)]
    pub exited: Vec<RecoverablePane>,
    /// Panes whose holders ended under them while no node ran (the machine
    /// restarted, the holder was lost or failed, a start never finished),
    /// so a saved layout opens a new shell in their place.
    pub ended: Vec<String>,
    /// Panes whose holders run or may still run, never started a second
    /// time.
    pub present: Vec<String>,
    /// A subset of `ended`, including records not yet saved in the layout.
    pub recoverable: Vec<RecoverablePane>,
}

/// Where a pane's screen is in its scrollback, in rows above the bottom
/// (the scroll metrics a client reads).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HolderScroll {
    pub offset_from_bottom: u64,
    pub max_offset_from_bottom: u64,
}

/// The processes a pane's terminal holds: its program, which is the shell
/// of a shell pane, and the foreground process group with its members'
/// names, or none when the system cannot say.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HolderProcesses {
    pub shell: u32,
    pub foreground: Option<HolderForeground>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HolderForeground {
    pub group: u32,
    /// Each member's pid and name, in the order the holder listed them.
    pub members: Vec<(u32, String)>,
    /// The folders the members other than the pane's shell work in, as the
    /// pane's machine observes them (`hide_platform::process::observed_cwd_of`),
    /// in the wire spelling, each once; `None` when it could not say for one
    /// of them, or the node predates this field, which a caller guarding a
    /// folder takes as unknown, never as no folder.
    #[serde(default)]
    pub folders: Option<Vec<String>>,
}

/// One process in a pane as its machine's kernel says it is now, read
/// afresh for the call ([`PaneHolders::process`]): when it started, the
/// process that started it, and its arguments, the program first, bounded
/// as a [`ForegroundProgram`]'s are and empty when the system cannot read
/// them.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HolderProcess {
    pub started: u64,
    pub parent: Option<u32>,
    pub argv: Vec<String>,
}

/// A key the engine presses by name, which the pane's holder encodes for
/// its program's keyboard modes when it is written.
pub use hide_holder_protocol::Key as HolderKey;

/// What the engine types into a pane (PRD engine-bundle-3-core-owns D-21):
/// bytes as they are, or a paste and named keys the pane's holder encodes
/// for its program's modes when they are written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "input", rename_all = "snake_case")]
pub enum PaneInput {
    Bytes(#[serde(with = "base64_bytes")] Vec<u8>),
    Paste(#[serde(with = "base64_bytes")] Vec<u8>),
    Keys(Vec<HolderKey>),
}

/// A pane's start and program as its record names them
/// ([`PaneHolders::proof`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HolderProof {
    /// The start of the pane the record is, never reused by another start.
    pub incarnation: u64,
    /// The pane's program, which leads its terminal's session: the shell of
    /// a shell pane.
    pub program: u32,
    /// When the program started, as the system's process start time reads,
    /// so a pid the system gave another process since is told apart.
    pub started: u64,
}

/// What a pane's holder says of its pane now (PRD engine-bundle-3-core-owns
/// D-18, D-21), whole each time any of it changed, so a watcher that missed
/// one is put right by the next. The holder sends it on a connection of its
/// own that takes nothing over and needs no screen, so a pane no screen
/// shows is followed as one that is shown.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct PaneFacts {
    /// The program's OSC 7501 lifecycle report, absent on older peers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program_status: Option<Box<ProgramStatus>>,
    /// The holder's last screen-mode fact, false for a holder or node
    /// built before the negotiated alternate-screen extension.
    #[serde(default)]
    pub alternate_screen: bool,
    /// The folder the pane's shell last reported (OSC 7, or OSC 9;9 from
    /// Windows PowerShell's prompt), in the wire spelling; `None` until it
    /// reported one.
    pub cwd: Option<String>,
    /// The terminal's title (OSC 0 or 2), `None` when none was set or the
    /// last one was empty.
    pub title: Option<String>,
    /// The bells the program rang since the holder started.
    pub bells: u64,
    /// The prompts the shell marked (OSC 133;A) since the holder started:
    /// Hide's shell integration marks its first one once the user's own
    /// startup files are done.
    pub prompts: u64,
    /// Whether the program has bracketed paste on (mode 2004), so a text
    /// typed for it as one paste is wrapped in its start and end marks.
    pub bracketed_paste: bool,
    /// Whether the terminal edits input a line at a time before its program
    /// reads it (canonical mode), as the holder read it: a program reads
    /// keys only once it turns that off, and until then an Enter typed for
    /// it arrives as a line break. `None` where the holder cannot say (a
    /// Windows console its helper could not read) or the holder or node was
    /// built before it.
    #[serde(default)]
    pub line_editing: Option<bool>,
    /// The program in the terminal's foreground other than the pane's own
    /// program, `None` while the pane's program holds the terminal or the
    /// system cannot say ([`Self::foreground_unread`]).
    pub foreground: Option<ForegroundProgram>,
    /// Whether the system could not say what holds the terminal, so a
    /// `None` foreground is no evidence that the pane's own program holds
    /// it. False from a holder or node built before it, which read such a
    /// terminal as the shell's.
    #[serde(default)]
    pub foreground_unread: bool,
    /// The holder confirmed that the pane's own program holds the terminal.
    /// A holder or node without that confirmation leaves this false.
    #[serde(default)]
    pub shell_foreground: bool,
    /// What the pane's screen rules read on its screen.
    pub screen: ScreenRead,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProgramStatus {
    pub app: String,
    pub state: ProgramState,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgramState {
    Idle,
    Working,
    Blocked,
    Done,
    Error,
}

/// The program in a pane's foreground, as an agent definition's
/// `executables` recognize it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ForegroundProgram {
    pub pid: u32,
    /// The program's name without its folder or `.exe`; for a runtime that
    /// runs a script (node, bun, deno, python), the script's name without
    /// its folder or extension, so a wrapped agent is recognized.
    pub name: String,
    /// The installed package, when the holder can identify it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// Its arguments, the program first; empty when the system cannot
    /// read them. At most
    /// [`MAX_FOREGROUND_ARGS`] of at most [`MAX_FOREGROUND_ARGV_BYTES`] in
    /// all, the bounds on a resume's arguments.
    pub argv: Vec<String>,
}

/// The most arguments a [`ForegroundProgram`] carries.
pub const MAX_FOREGROUND_ARGS: usize = 64;
/// The most bytes a [`ForegroundProgram`]'s arguments carry in all.
pub const MAX_FOREGROUND_ARGV_BYTES: usize = 8 * 1024;

/// A state a pane's screen rules can read.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenState {
    Idle,
    Working,
    Blocked,
    Unknown,
}

/// What a pane's screen rules read, or why they read nothing.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "read", rename_all = "snake_case")]
pub enum ScreenRead {
    /// The pane was given no rules.
    #[default]
    NoRules,
    /// The state of the highest-priority rule that matched the screen, or
    /// the last such state when the latest match says the screen proves
    /// nothing; `Unknown` when no rule matched.
    Read {
        state: ScreenState,
        rule: Option<String>,
    },
    /// The rules cannot be evaluated on this pane, under a stable code:
    /// [`UNSUPPORTED_HOLDER`], [`NO_RULES_FOR_HOLDER`], [`WATCH_LOST`], or the holder's own
    /// refusal of the rules it was given.
    Unknown { reason: String },
}

/// The pane's holder was built before pane facts: its screen is read by no
/// rules, and its folder, title and foreground are not followed.
pub const UNSUPPORTED_HOLDER: &str = "unsupported_holder";
/// Every rule set for the pane's agent needs a newer evaluator than its
/// holder has.
pub const NO_RULES_FOR_HOLDER: &str = "no_rules_for_holder";
/// The pane's facts are not followed now: its watch ended some other way than
/// with the pane (another watch took it, or the connection broke, after which
/// its node opens it again a few times).
pub const WATCH_LOST: &str = "watch_lost";

/// One agent's screen rule sets for a pane, highest priority first (the
/// operator's file, then the built-in one, PRD D-20): the node sends its
/// holder the first one the holder's evaluator can run (its
/// `min_engine_version` at most the holder's); when none fits, the pane's
/// screen reads [`NO_RULES_FOR_HOLDER`].
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ScreenRules {
    /// The agent definition's id, for the logs.
    pub agent: String,
    pub sets: Vec<RuleSet>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RuleSet {
    /// Where it came from, for the logs: `built-in` or the operator's file.
    pub source: String,
    pub version: String,
    pub min_engine_version: u32,
    /// The rule set as `hide_screen_rules::Manifest` serializes to JSON.
    pub manifest: String,
}

/// A read of a pane's screen with its styling kept, as escape sequences
/// ([`PaneHolders::read_styled`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "read", content = "rows", rename_all = "snake_case")]
pub enum StyledRead {
    /// The rows the screen shows now which an
    /// agent's composer is judged on.
    Screen,
    /// The last rows of the screen and its scrollback, soft wraps joined
    /// (a holder built before that keeps them), at most this many.
    Rows(u16),
}

/// Told each pane's id and its facts ([`PaneHolders::watch_facts`]).
pub type PaneFactsSink = std::sync::Arc<dyn Fn(&str, &PaneFacts) + Send + Sync>;

/// Why a holder call did not do what was asked. A caller branches on the
/// kind and shows the message.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum HolderError {
    /// The node has no such pane: never started, or ended and forgotten.
    NoPane { message: String },
    /// The node refused, under a stable code: the cap of holders, a pane
    /// started with another command, a holder that could not start.
    Refused { code: String, message: String },
    /// The holder could not be reached or did not answer, or the node's link
    /// did not carry the call.
    Unreachable { message: String },
}

impl std::fmt::Display for HolderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoPane { message } | Self::Unreachable { message } => {
                formatter.write_str(message)
            }
            Self::Refused { code, message } => write!(formatter, "{code}: {message}"),
        }
    }
}

impl std::error::Error for HolderError {}

/// A node's pane holders as the core's own engine asks them. Every call
/// blocks until the node answers, so none is made under the runtime lock.
pub trait PaneHolders: Send + Sync {
    /// Node-side binding for one connection. The returned adapter retains
    /// its state-folder ownership guard, including while a timed-out call
    /// still runs. Only the host's connection slot calls this method.
    fn own(
        self: std::sync::Arc<Self>,
        _within: std::time::Duration,
    ) -> Result<std::sync::Arc<dyn PaneHolders>, HolderError> {
        Err(HolderError::Refused {
            code: "pane_ownership_unsupported".to_owned(),
            message: "this node cannot establish pane ownership".to_owned(),
        })
    }
    /// Issue locally before submission; a definitely unsent request must
    /// also be retired, so a later number cannot strand its gap.
    fn request(&self) -> Result<HolderRequest, HolderError> {
        Err(reservation_unsupported())
    }
    fn retire(&self, _request: HolderRequest) -> Result<(), HolderError> {
        Err(reservation_unsupported())
    }
    /// Persist existence before publication. A restart must explicitly name
    /// the previous incarnation; ordinary retries pass the same intent.
    fn reserve(
        &self,
        _start: &HolderStart,
        _previous: Option<u64>,
        _request: HolderRequest,
    ) -> Result<HolderReservation, HolderError> {
        Err(reservation_unsupported())
    }
    fn start_reserved(
        &self,
        _start: &HolderStart,
        _reserved: HolderReservation,
        _request: HolderRequest,
    ) -> Result<(), HolderError> {
        Err(reservation_unsupported())
    }
    fn cancel(&self, _intent: &HolderIntent, _request: HolderRequest) -> Result<(), HolderError> {
        Err(reservation_unsupported())
    }
    /// Brings the pane `start` names to this node's build (with-hide/hide-private#646):
    /// when its holder runs from another build's version folder and its
    /// shell runs alone, ends that holder and starts the pane again under the
    /// same id from `start` (a shell, in `start.cwd`), replacing the earlier
    /// incarnation, and attaches its screen again. A pane already on this
    /// build is [`HolderRenewal::Current`], and one it does not renew,
    /// nothing of it ended, [`HolderRenewal::Kept`]. A node that cannot
    /// renew keeps every pane.
    /// The caller issues `request` from the same numbering as new panes and
    /// retires it once the outcome is definite. An unknown replacement keeps
    /// its pending number and reservation until connection-owner turnover.
    fn renew(
        &self,
        _start: &HolderStart,
        _request: HolderRequest,
    ) -> Result<HolderRenewal, HolderError> {
        Ok(HolderRenewal::Kept {
            code: "holder_renewal_unsupported".to_owned(),
            message: "this node cannot renew a pane's holder".to_owned(),
        })
    }
    /// How a pane started with no program runs its shell, when it runs one
    /// with Hide's shell integration, which marks its first prompt on its
    /// screen: what a start into such a pane waits for. `None` for a shell
    /// that marks nothing.
    fn shell_launch(&self) -> Option<crate::protocol::ShellLaunch> {
        None
    }
    /// Ends the pane, its program and everything it started, then its
    /// holder. Answers the settled record's incarnation, or `None` when an
    /// older node settled it without naming the incarnation; `NoPane` when
    /// no record existed.
    fn terminate(&self, pane: &str) -> Result<Option<u64>, HolderError>;
    /// The pane's last `lines` rows as text, soft wraps joined, and whether
    /// rows were left out.
    fn read(&self, pane: &str, lines: u16) -> Result<(String, bool), HolderError>;
    /// Plain recent text and the active styled screen from one holder
    /// read, by `within`. An older node can return just the plain text.
    fn read_with_screen(
        &self,
        pane: &str,
        lines: u16,
        within: std::time::Duration,
    ) -> Result<PaneRead, HolderError>;
    /// The pane's screen or last rows with their styling, and whether rows
    /// were left out; a holder built before styled reads is refused
    /// [`UNSUPPORTED_HOLDER`].
    fn read_styled(&self, pane: &str, read: StyledRead) -> Result<(String, bool), HolderError>;
    /// The rows the pane's screen shows now, wherever it is scrolled to,
    /// as text with soft wraps joined; a holder
    /// built before visible reads is refused [`UNSUPPORTED_HOLDER`].
    fn read_visible(&self, pane: &str) -> Result<String, HolderError>;
    /// Where the pane's screen is in its scrollback, after moving it to
    /// `to` rows above the bottom when asked; the connection that holds the screen is sent the
    /// moved screen. A holder built before scroll asks is refused
    /// [`UNSUPPORTED_HOLDER`].
    fn scroll(&self, pane: &str, to: Option<u64>) -> Result<HolderScroll, HolderError>;
    /// The pane's program and its terminal's foreground processes, waiting
    /// at most `within` for them, so a caller that reads many panes shares
    /// one deadline among them.
    fn processes(
        &self,
        pane: &str,
        within: std::time::Duration,
    ) -> Result<HolderProcesses, HolderError>;
    /// The process `pid` as the kernel of the pane's machine says it is
    /// now, read afresh and never from what the pane's watch last said;
    /// `None` when no such process runs under the pane's program, waiting at
    /// most `within` for the pane's program. What a start with a profile
    /// is decided by (`hide agent exec`); a node that predates the ask
    /// refuses it, which leaves that start's result unknown.
    fn process(
        &self,
        pane: &str,
        pid: u32,
        within: std::time::Duration,
    ) -> Result<Option<HolderProcess>, HolderError>;
    /// Which start of the pane runs now and the program it runs, as the
    /// pane's record says (PRD engine-bundle-3-core-owns D-9): what a
    /// process that names the pane is proved against. Read from the record
    /// alone, never from the holder, so a holder that does not answer cannot
    /// vouch for anything; a pane whose holder is still starting its program
    /// is refused [`PANE_STARTING`], one whose program has ended
    /// [`PANE_NOT_RUNNING`].
    fn proof(&self, pane: &str) -> Result<HolderProof, HolderError>;
    /// [`Self::proof`] for a process that runs in the pane and asks for it:
    /// the holder starts the program before its record names it, so a
    /// program that calls `hide` at once can find its pane still starting
    /// (with-hide/hide-private#719). A start under way is waited for, by its
    /// settling rather than a time, until `within`, and a pane still
    /// starting then is refused [`PANE_STARTING`].
    fn proof_once_started(
        &self,
        pane: &str,
        _within: std::time::Duration,
    ) -> Result<HolderProof, HolderError> {
        self.proof(pane)
    }
    /// Each pane this node runs whose program is alive, with that program,
    /// read from the records alone as [`Self::proof`] is: where a node looks
    /// for the pane of a caller that runs in none. A link asks the node on
    /// its other end instead, and names none itself.
    fn running(&self) -> Vec<hide_kit::panes::RunningPane> {
        Vec::new()
    }
    /// Keeps what a program in `pane` said the pane shows, for
    /// [`Self::running`] to name.
    fn note_shown(&self, _pane: &str, _shown: &hide_kit::panes::Shown) -> std::io::Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
    /// Types `input` into the pane through the connection that holds its
    /// screen, in order with every other key typed there; a pane whose
    /// screen was let go is attached again for it. It is the engine's
    /// typing, never reported as the operator's.
    fn input(&self, pane: &str, input: PaneInput) -> Result<(), HolderError>;
    /// [`PaneHolders::input`] as the sleep of the pane's agent types it: the
    /// keys that end the agent and the line that wakes it, the only input a
    /// pane whose agent is asleep takes. Any other input to such a pane is
    /// refused `pane_asleep`, and what was waiting to be written when it
    /// went to sleep is cancelled, so nothing typed for its agent reaches the
    /// shell under it. A node that keeps no such distinction takes it as
    /// [`PaneHolders::input`].
    fn sleeper_input(&self, pane: &str, input: PaneInput) -> Result<(), HolderError> {
        self.input(pane, input)
    }
    /// Types a letter: `text`'s parts in order, at most
    /// `hide_holder_protocol::MAX_SUBMIT_PARTS`, then `submit` once `gap`
    /// has passed, as one submission, holding
    /// the operator's keys typed into the pane meanwhile and writing them
    /// after the submit in the order typed (PRD engine-bundle-3-core-owns
    /// D-13). Returns once the submit was handed over.
    fn letter(
        &self,
        pane: &str,
        text: Vec<PaneInput>,
        submit: PaneInput,
        gap: std::time::Duration,
    ) -> Result<(), HolderError>;
    /// What the node's start found of its holders, once it has looked at
    /// every record, waiting at most `timeout` for it: refused
    /// `recovery_unfinished` when it has not finished by then.
    fn recovered(&self, timeout: std::time::Duration) -> Result<HolderRecovery, HolderError>;
    /// Tells `ended`, from now on, the id of each pane whose program exits
    /// on its own, whether or not a screen is attached, so the engine closes
    /// it when its program ends, and of each pane the node ended for a close
    /// the engine did not ask for (a host's window ending a guest's pane,
    /// `hide_node::terminal::holder::Holders::end_for_host`), told once. A
    /// pane ended by [`PaneHolders::terminate`] is not told.
    fn watch_ends(&self, ended: PaneEnded);
    /// Tells `sink`, from now on, each pane's facts whenever they change,
    /// for every pane the node starts or found running, whether or not a
    /// screen shows it; a pane whose holder does not send facts is told once
    /// with [`ScreenRead::Unknown`] and [`UNSUPPORTED_HOLDER`].
    fn watch_facts(&self, sink: PaneFactsSink);
    /// Gives the pane's holder `rules` to read its screen by, in place of
    /// any it had, or none; kept by the node and given again to a holder it
    /// reaches anew.
    fn set_rules(&self, pane: &str, rules: Option<ScreenRules>) -> Result<(), HolderError>;
}

/// One thing the core's engine asks a node's holders, by the node link
/// (PRD engine-bundle-3-core-owns D-22): each [`PaneHolders`] request as it
/// crosses [`crate::protocol::Call::Pane`], whichever machine the node is.
/// The answer is a [`PaneAnswer`] of the shape the request names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum PaneCall {
    /// [`PaneHolders::reserve`]; answers the reservation.
    Reserve {
        start: HolderStart,
        previous: Option<u64>,
        request: HolderRequest,
    },
    StartReserved {
        start: HolderStart,
        reserved: HolderReservation,
        request: HolderRequest,
    },
    Cancel {
        intent: HolderIntent,
        request: HolderRequest,
    },
    Retire {
        request: HolderRequest,
    },
    /// [`PaneHolders::renew`]; answers a [`HolderRenewal`].
    Renew {
        start: HolderStart,
        request: HolderRequest,
    },
    /// [`PaneHolders::shell_launch`]; answers an optional
    /// [`crate::protocol::ShellLaunch`].
    ShellLaunch,
    /// [`PaneHolders::terminate`]; answers `Option<u64>` (the settled
    /// record's incarnation, or `null` from an older node).
    Terminate {
        pane: String,
    },
    /// [`PaneHolders::read`]; answers a [`PaneText`].
    Read {
        pane: String,
        lines: u16,
        /// On a read that also asks for its styled screen, how long the
        /// node may wait for its holder. Older nodes ignore this field.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        screen_within_ms: Option<u64>,
    },
    /// [`PaneHolders::read_styled`]; answers a [`PaneText`].
    ReadStyled {
        pane: String,
        read: StyledRead,
    },
    /// [`PaneHolders::read_visible`]; answers a [`PaneText`].
    ReadVisible {
        pane: String,
    },
    /// [`PaneHolders::scroll`]; answers a [`HolderScroll`].
    Scroll {
        pane: String,
        to: Option<u64>,
    },
    /// [`PaneHolders::processes`]; answers [`HolderProcesses`].
    Processes {
        pane: String,
    },
    /// [`PaneHolders::process`]; answers an optional [`HolderProcess`].
    Process {
        pane: String,
        pid: u32,
    },
    /// [`PaneHolders::proof`]; answers a [`HolderProof`].
    Proof {
        pane: String,
    },
    /// [`PaneHolders::input`]; answers nothing.
    Input {
        pane: String,
        input: PaneInput,
    },
    /// [`PaneHolders::sleeper_input`]; answers nothing.
    SleeperInput {
        pane: String,
        input: PaneInput,
    },
    /// [`PaneHolders::letter`]; answers nothing once the submit was handed
    /// over.
    Letter {
        pane: String,
        text: Vec<PaneInput>,
        submit: PaneInput,
        gap_ms: u64,
    },
    /// [`PaneHolders::recovered`]; answers [`HolderRecovery`].
    Recovered {
        timeout_ms: u64,
    },
    /// [`PaneHolders::set_rules`]; answers nothing.
    SetRules {
        pane: String,
        rules: Option<ScreenRules>,
    },
}

/// A pane's text as a read answers it, and whether rows were left out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneText {
    pub text: String,
    pub truncated: bool,
}

/// A read's normal text and, if requested and available, its styled active
/// screen. An older node sends the same text fields without `screen`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneRead {
    #[serde(flatten)]
    pub body: PaneText,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
}

/// What a node answers a [`PaneCall`] with: the request's answer, or the
/// holders' own refusal, which keeps its kind and code across the link.
pub type PaneAnswer = Result<serde_json::Value, HolderError>;

/// What a node's pane watch ([`crate::protocol::Call::PaneWatch`]) reports,
/// until the core answers a report with false: each pane's facts whenever
/// they change, each pane whose program exited on its own, and, once a
/// second with nothing else to say, that it still watches, so a core that
/// no longer listens is heard within a second.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "report", rename_all = "snake_case")]
pub enum PaneWatchReport {
    Facts { pane: String, facts: PaneFacts },
    Ended { pane: String },
    Quiet,
}

/// How many pane requests ([`crate::protocol::Call::is_pane`]) a node works
/// on at once, and the core admits per node: a restore's eight starts, and
/// the one pane watch beside them.
pub const PANE_LANE: usize = 9;

/// How often a quiet pane watch says it still watches.
pub const PANE_WATCH_QUIET: std::time::Duration = std::time::Duration::from_secs(1);

/// The most reports a node's pane watch keeps waiting for its core: one
/// facts per pane and the panes that ended, for the node's cap of holders.
/// Past it the oldest facts go first (the pane's next facts put it right);
/// an end is never dropped while a facts report can make room.
pub const PANE_WATCH_CAP: usize = 4 * 128;

/// Bytes as base64 text in a JSON line.
mod base64_bytes {
    use base64::Engine;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&base64::engine::general_purpose::STANDARD.encode(bytes))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        base64::engine::general_purpose::STANDARD
            .decode(text)
            .map_err(serde::de::Error::custom)
    }
}

fn reservation_unsupported() -> HolderError {
    HolderError::Refused {
        code: "pane_reservation_unsupported".to_owned(),
        message: "this node cannot reserve a pane before publication".to_owned(),
    }
}

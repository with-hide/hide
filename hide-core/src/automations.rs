//! Automations (PRD automations): an agent started on a schedule with the
//! same task, by the core of the machine that runs it (D-21).
//!
//! This module decides and remembers and makes no call: the book of
//! automations and each one's run records, what the clock asks of an
//! automation when its time comes, the run's first prompt, and the file the
//! book is kept in. `runtime/automations.rs` connects it to the runtime: the
//! events, the tick, the starts and the snapshot section.
//!
//! A run is one agent in one terminal (D-03, D-13). An automation runs one
//! run at a time (D-14); a time that came while the machine slept or the
//! core was off runs once when it is back, under one line that counts what
//! was missed (D-15). Records are capped per automation (D-18, engineering
//! 15): past the cap the oldest finished one goes, never a run that is open.
//!
//! A once automation (mission-104) has one time: once its run for that time
//! ended it is done ([`Automation::done`]), keeps its records, and its last
//! run that ended waits in the operator's Needs You until they open it
//! ([`Automation::look_run`]).
//!
//! An automation runs an agent or a bot ([`Runner`], PRD bot-automation
//! D-01, D-02). A bot automation's time writes a new post in that bot's room
//! through the operator's own post path, and its run ends the moment the
//! post is placed, keeping the thread's number ([`Run::thread`], D-28): the
//! bot does the work, a time is never skipped for a post still at work
//! (D-13), and its results live in the bot alone (D-18).

pub(crate) mod schedule;

use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

use crate::model::InterfaceLanguage;

pub use schedule::{Asked, Clock, Day, FromNow, Meaning, ONCE_HORIZON_DAYS, Schedule, Weekday};

/// Records kept per automation (D-18): runs, skips and missed lines.
pub const RECORD_CAP: usize = 50;
/// Automations one core keeps (engineering 15): a create at it drops the
/// done once automation that ended first, and is refused only when none is
/// done (mission-104 O-5).
pub const AUTOMATION_CAP: usize = 100;
/// Attempts one run makes before it ends failed (D-17).
pub const MAX_ATTEMPTS: u32 = 3;
/// The file is refused past this size rather than read. A book filled to
/// every cap below with the widest text JSON writes stays under it
/// (`a_book_at_every_cap_reads_back`: 91,466,700 bytes at `RESULT_CAP` 32,
/// measured), so a book this core wrote is never refused.
pub(crate) const READ_CAP: u64 = 96 * 1024 * 1024;
/// What an automation keeps of the Views its runs' agents opened for the
/// operator (`Run::results`), counted across all its runs: one entry per
/// View a run's agent opened, the same View again in a run counted once.
/// A write past it drops the oldest result, whichever run holds it, and logs
/// it (`automation.result_dropped`); nothing is ever refused, since a result
/// is a pointer the operator can do without. A read of a book written with a
/// larger cap cuts to the newest. The runs a record cap drops take their
/// results with them.
pub const RESULT_CAP: usize = 32;
/// The longest address (a file's path or a page's URL, in bytes) a run's
/// result keeps; a View whose address is longer is not recorded.
pub const RESULT_ADDRESS_LIMIT: usize = 1024;
const SCHEMA_VERSION: u32 = 1;
const NAME_CAP: usize = 80;
const TASK_CAP: usize = 16 * 1024;
/// The line every run's first prompt carries after the task: a result is
/// shown in a View, which is how it reaches the operator (`Run::results`),
/// a page (an HTML file or a URL) with `hide browser open` so it is drawn
/// rather than shown as its source, any other file with `hide file open`,
/// and a run with nothing to show just ends. A reminder in the prompt, not a
/// check at the run's end, so it reads the same for every agent on every
/// system. It is typed into the run's conversation
/// as the operator's words, so it is in the operator's language, which the
/// agent then answers in.
fn result_line(language: InterfaceLanguage) -> &'static str {
    match language {
        InterfaceLanguage::English => {
            "[Result] If you made a result, show an HTML page or a URL with `hide browser open <path>` and any other file with `hide file open <path>`. If there is nothing to make, just finish."
        }
        InterfaceLanguage::Korean => {
            "[결과] 결과를 만들었으면 HTML 페이지나 URL은 `hide browser open <경로>`로, 그 밖의 파일은 `hide file open <경로>`로 보여 줘. 만들 게 없으면 그냥 끝내."
        }
        InterfaceLanguage::Japanese => {
            "[結果] 結果を作ったら、HTMLページやURLは `hide browser open <パス>` で、それ以外のファイルは `hide file open <パス>` で見せて。作るものがなければそのまま終えて。"
        }
        InterfaceLanguage::SimplifiedChinese => {
            "[结果] 如果做了结果，HTML 页面或 URL 用 `hide browser open <路径>` 打开，其他文件用 `hide file open <路径>` 打开给我看。没有要做的就直接结束。"
        }
    }
}

/// How a finished run ended, in the words its record shows on the screen
/// (`automation.record.*` in the web catalogs).
fn ended_words(run: &Run, language: InterfaceLanguage) -> String {
    use InterfaceLanguage::{English, Japanese, Korean, SimplifiedChinese};
    let moved = run.reason.as_deref() == Some(MACHINE_CHANGED);
    let attempt = run.attempt;
    match (run.state, language) {
        (RunState::Succeeded, English) => "Succeeded".to_owned(),
        (RunState::Succeeded, Korean) => "성공".to_owned(),
        (RunState::Succeeded, Japanese | SimplifiedChinese) => "成功".to_owned(),
        (RunState::Failed, English) if attempt == 1 => "Failed · 1 try".to_owned(),
        (RunState::Failed, English) => format!("Failed · {attempt} tries"),
        (RunState::Failed, Korean) => format!("실패 · {attempt}번 시도"),
        (RunState::Failed, Japanese) => format!("失敗 · {attempt}回試行"),
        (RunState::Failed, SimplifiedChinese) => format!("失败 · 尝试 {attempt} 次"),
        (RunState::Stopped, English) if moved => "Stopped · read on another computer".to_owned(),
        (RunState::Stopped, Korean) if moved => "멈춤 · 기계 바뀜".to_owned(),
        (RunState::Stopped, Japanese) if moved => "停止 · コンピュータが変わった".to_owned(),
        (RunState::Stopped, SimplifiedChinese) if moved => "已停止 · 换了电脑".to_owned(),
        (RunState::Stopped, English) => "Stopped · ended by a person".to_owned(),
        (RunState::Stopped, Korean) => "멈춤 · 사람이 끝냄".to_owned(),
        (RunState::Stopped, Japanese) => "停止 · 人が終了".to_owned(),
        (RunState::Stopped, SimplifiedChinese) => "已停止 · 由人结束".to_owned(),
        (RunState::Starting | RunState::Running, _) => unreachable!("a finished run"),
    }
}
/// The last answer a run keeps for the next one: one paragraph (D-10).
const ANSWER_CAP: usize = 1_000;
/// A failure's code as a run keeps it.
const REASON_CAP: usize = 64;
/// Closes waiting in the book (engineering 15): a run's, an opening's and
/// a removed automation's. Each run has one at most, so the cap holds every
/// automation's few; past it the oldest goes, logged.
pub const CLEANUP_CAP: usize = 4 * AUTOMATION_CAP;
/// How late a time may be noticed and still run as itself: the core's tick
/// runs every 250 ms, so a later notice means the machine slept or the core
/// was off, and the time runs as a missed one (D-15).
pub const LATE_MS: u64 = 2 * 60 * 1000;
/// Times counted for one missed line at most; a core off for longer still
/// writes one line, and the count says at least this.
const MISSED_COUNT_CAP: u32 = 10_000;

/// The agent, model and effort a run starts with (D-07), as the agent start
/// names them.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentChoice {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

/// Where a run works (D-08): the automation's own folder under
/// `~/hide/automations` (`default`), or a project's folder the operator
/// chose, and then, in a Git project, a new worktree for each run when asked.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folder {
    pub path: String,
    #[serde(default)]
    pub default: bool,
    #[serde(default)]
    pub worktree: bool,
}

/// A bot automation's bot and what its posts take (PRD bot-automation
/// D-04, D-15, D-20): the agent, model and effort a post's box picks, none
/// following the bot's own settings from its next post; and a registered
/// project of this machine by its id, which the post names as an
/// `@project` chip would, none following the bot's default project.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotRun {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<crate::model::DeskSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}

/// What an automation's time starts (PRD bot-automation D-02): an agent in
/// a folder, a run being that agent's terminal; or a new post in a bot's
/// room, a run being that post.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Runner {
    Agent { agent: AgentChoice, folder: Folder },
    Bot(BotRun),
}

/// Why an automation is not running on schedule. Only the operator's own
/// pause is quiet; the others are failures a person fixes, which the
/// automation raises on its own Needs You line (D-12, B23).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PauseReason {
    Operator,
    LoginExpired,
    FolderMissing,
    AgentMissing,
    /// The project's folder has no branch out (a detached HEAD), so a run
    /// has no branch to work on there (D-08).
    FolderDetached,
    /// The book was read by the core of another machine than the one the
    /// automation was made on (an earlier build moved the core): it runs
    /// there only once a
    /// person resumes it.
    MachineChanged,
    /// Its own folder lies inside a Git repository (a home folder that is
    /// one), which Hide reads as that repository's, so no run can start in
    /// the folder itself: a project folder is the person's choice.
    FolderInRepository,
    /// The bot it writes to was deleted (PRD bot-automation D-14): it waits
    /// for another bot or an agent to be chosen.
    BotDeleted,
}

impl PauseReason {
    /// Whether the automation stopped itself for a person to fix: its own
    /// Needs You line (D-12).
    pub fn asks(self) -> bool {
        self != Self::Operator
    }

    /// The code a run that stopped for it ends with, and the one the CLI
    /// and a refusal name it by.
    pub fn code(self) -> &'static str {
        match self {
            Self::Operator => "automation_paused",
            Self::LoginExpired => "automation_login_expired",
            Self::FolderMissing => "automation_folder_missing",
            Self::AgentMissing => "automation_agent_missing",
            Self::FolderDetached => "automation_folder_detached",
            Self::MachineChanged => MACHINE_CHANGED,
            Self::FolderInRepository => "automation_folder_in_repository",
            Self::BotDeleted => "automation_bot_deleted",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pause {
    pub reason: PauseReason,
    pub at_unix_ms: u64,
}

/// What started a run (B19, B20).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    Scheduled,
    Manual,
    Missed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    /// Its agent is being started (an attempt's start, or the next attempt's).
    Starting,
    Running,
    Succeeded,
    /// Every attempt failed (D-17), or a failure a person fixes stopped it
    /// before its agent ran.
    Failed,
    /// It ended with no answer by a person's hand: [■ 멈추기], or a turn
    /// they ended in the run's terminal while the automation screen showed
    /// it (B16); or, with the code `automation_machine_changed`, the core
    /// moved to another machine while it went.
    Stopped,
}

impl RunState {
    pub fn active(self) -> bool {
        matches!(self, Self::Starting | Self::Running)
    }
}

/// What a run's conversation spent, as Hide's usage ledger read it from
/// the agent's own records (D-26, B39): its new tokens (input, output and
/// cache writes) and their price in millionths of a dollar; `unpriced` says
/// some calls had no price, so the amount is a lower bound.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spend {
    pub tokens: u64,
    pub micro_usd: u64,
    #[serde(default)]
    pub unpriced: bool,
}

impl Spend {
    pub fn add(&mut self, other: Spend) {
        self.tokens = self.tokens.saturating_add(other.tokens);
        self.micro_usd = self.micro_usd.saturating_add(other.micro_usd);
        self.unpriced |= other.unpriced;
    }
}

/// The agent's conversation, which a finished run is opened again by
/// (D-13): the provider's own session id.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conversation {
    pub kind: String,
    pub id: String,
}

/// A start under its intent, an attempt's or an opening's, as it was first
/// made: every ask of it, after a start that stopped partway or by a core
/// that started again, is this one spawn (B36, engineering 11). Fixed once
/// made, so a first prompt that would read differently now (the last run's
/// whole answer read since, an edited task) or an edited agent or folder
/// never makes the same intent a different spawn. Kept until its agent
/// registered or the start ended.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ask {
    /// The spawn as the coordination layer takes it, whose shape that layer
    /// owns: one this build cannot read (written by a build whose spawn
    /// differs) is none, which ends this start alone as a transient failure
    /// rather than setting the whole book aside (`read_command`).
    #[serde(deserialize_with = "read_command")]
    pub command: Option<crate::coordination::Command>,
    /// The branch of the run's own worktree the start makes, when the
    /// automation makes one per run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<String>,
}

impl Ask {
    /// The intent the start is asked under; an ask is always a spawn, and
    /// one that could not be read names none.
    pub fn intent(&self) -> Option<&str> {
        match self.command.as_ref()? {
            crate::coordination::Command::Spawn { intent, .. } => Some(intent),
            _ => None,
        }
    }
}

/// A stored spawn command, or none when this build cannot read its shape.
fn read_command<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<crate::coordination::Command>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

/// A finished run's conversation opened again in a terminal (B17): it does
/// not count as running and holds the record from the cap (B28).
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Opened {
    /// The number of this opening, which the start's intent names.
    pub number: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    /// Its start, until its agent registered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<Ask>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub number: u64,
    pub trigger: Trigger,
    /// The time it ran for; none for a manual run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_unix_ms: Option<u64>,
    pub started_at_unix_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at_unix_ms: Option<u64>,
    pub state: RunState,
    /// The attempt running now or last (D-17), from 1.
    pub attempt: u32,
    /// Why the last attempt failed or the run ended, as a code the screen
    /// words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The agent's coordination record, which names its pane, and its
    /// conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<Conversation>,
    /// The agent's last answer when it finished the task (D-10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// The branch of the run's own worktree, when the automation makes one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The run's terminal still waits to be closed: a finished run's closes
    /// once nothing in it waits on the operator (B15).
    #[serde(default)]
    pub closing: bool,
    #[serde(default)]
    pub seen: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened: Option<Opened>,
    /// The conversation could not be opened again (B18).
    #[serde(default)]
    pub conversation_missing: bool,
    /// How many times its conversation was opened again: each opening
    /// starts under its own intent (B18).
    #[serde(default)]
    pub opens: u32,
    /// The current attempt's start, until its agent registered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<Ask>,
    /// What its conversation spent, as last read; kept once the ledger's
    /// seven days no longer hold it (D-26).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spend: Option<Spend>,
    /// The Views its agent opened for the operator, oldest first, each
    /// once: what the run's screen lists as its 결과 and opens again from
    /// here. Capped across the automation's runs (`RESULT_CAP`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub results: Vec<RunResult>,
    /// The post a bot automation's run made (PRD bot-automation D-28): its
    /// mark is that thread's state now, read where it is shown, and it opens
    /// the room of the bot that took the post, whatever the automation
    /// writes to since. The run ends once the post is on disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<RunPost>,
}

/// The thread a bot run's post opened, and the bot whose room holds it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunPost {
    pub number: u64,
    pub bot: String,
}

/// A View the run's agent opened, as the run's 결과 keeps it: what the View
/// was (kind, name, address), so it opens again after its tab closed. It
/// names no device or checkout (the run's own tab is where it opens) and no
/// opener (the run's agent is, when the press comes).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunResult {
    /// The View's id when the agent opened it, which an open View is found
    /// by before its address is.
    pub display_id: String,
    pub at_unix_ms: u64,
    pub kept: crate::view_layout::KeptView,
}

impl RunResult {
    /// The name a row asks for this result by, in the snapshot and in
    /// `automation_run_result_open`: a short token of what it shows (kind,
    /// address and a diff's group), stable while the list moves.
    pub fn key(&self) -> String {
        self.kept.token()
    }

    fn shows_same(&self, other: &Self) -> bool {
        self.kept.same_view(&other.kept)
    }
}

impl Run {
    pub fn finished(&self) -> bool {
        !self.state.active()
    }
}

/// Whether a run counts as one the operator has not looked at (B1, B14): it
/// ended and no window opened it since. The automation's `unseen` count and
/// the phone's dot on each run read this.
pub fn run_unseen(state: RunState, seen: bool) -> bool {
    !state.active() && !seen
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SkipReason {
    /// The automation's run was still going (D-14).
    PreviousRunning,
    /// The agent's account read 100% before its reset (D-16).
    UsageLimit { agent: String },
    /// Hide Bot was off in Settings › Bots, so a bot automation's time
    /// wrote no post (PRD bot-automation D-17); it runs again by itself once
    /// Hide Bot is on.
    BotOff,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MissedReason {
    /// The core was not running.
    CoreOff,
    /// The machine slept.
    Asleep,
}

// Nearly every record is a run, so boxing it would only add an allocation.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Entry {
    Run(Run),
    /// Times skipped in a row for one reason, one line (D-14, D-16): from
    /// `at_unix_ms` to `last_unix_ms`, `count` of them.
    Skipped {
        at_unix_ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        last_unix_ms: Option<u64>,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        count: u32,
        reason: SkipReason,
    },
    /// The times that passed while nothing could run them, one line (D-15).
    Missed {
        first_unix_ms: u64,
        last_unix_ms: u64,
        count: u32,
        reason: MissedReason,
    },
}

fn one() -> u32 {
    1
}

fn is_one(count: &u32) -> bool {
    *count == 1
}

impl Entry {
    /// One time skipped for `reason`.
    pub fn skipped(at_unix_ms: u64, reason: SkipReason) -> Self {
        Self::Skipped {
            at_unix_ms,
            last_unix_ms: None,
            count: 1,
            reason,
        }
    }

    fn run(&self) -> Option<&Run> {
        match self {
            Self::Run(run) => Some(run),
            _ => None,
        }
    }

    /// A record the cap never drops: a run still going, or one whose
    /// conversation is open (B28).
    fn held(&self) -> bool {
        self.run()
            .is_some_and(|run| run.state.active() || run.opened.is_some() || run.closing)
    }
}

/// One automation. It is read and written through [`StoredAutomation`] so
/// an agent automation keeps the shape every earlier build wrote (`agent`
/// and `folder`), and a bot automation writes `bot` in their place, which
/// an earlier build refuses and sets the book aside for (PRD bot-automation
/// D-29), with no version of the whole book moved for it.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(try_from = "StoredAutomation")]
pub struct Automation {
    pub id: String,
    pub name: String,
    pub task: String,
    pub schedule: Schedule,
    /// What its time starts (PRD bot-automation D-02); an agent's folder is
    /// on the machine of the core that keeps it (D-21).
    pub runner: Runner,
    /// The node id of the machine it was made on. The book moves with the
    /// core; read by a core on another machine, the automation stops until a
    /// person resumes it there (`PauseReason::MachineChanged`). Empty in a
    /// book written before it was kept, which takes the reading core's.
    pub machine: String,
    pub paused: Option<Pause>,
    pub created_at_unix_ms: u64,
    /// The next time it runs; none while it is paused.
    pub next_due_unix_ms: Option<u64>,
    /// Oldest first.
    pub records: Vec<Entry>,
    pub next_run_number: u64,
    /// The run of a once automation whose end waits in the operator's Needs
    /// You until they open it (mission-104 O-4): the last one that ended,
    /// whatever its result. Kept in the book, so it outlasts the run's
    /// terminal and a restart.
    pub look_run: Option<u64>,
}

/// An automation as the book's file holds it: `agent` and `folder` for an
/// agent automation, `bot` alone for a bot automation, the rest as before.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredAutomation {
    id: String,
    name: String,
    task: String,
    schedule: Schedule,
    #[serde(default)]
    agent: Option<AgentChoice>,
    #[serde(default)]
    folder: Option<Folder>,
    #[serde(default)]
    bot: Option<BotRun>,
    #[serde(default)]
    machine: String,
    #[serde(default)]
    paused: Option<Pause>,
    created_at_unix_ms: u64,
    #[serde(default)]
    next_due_unix_ms: Option<u64>,
    #[serde(default)]
    records: Vec<Entry>,
    #[serde(default)]
    next_run_number: u64,
    #[serde(default)]
    look_run: Option<u64>,
}

impl TryFrom<StoredAutomation> for Automation {
    type Error = &'static str;

    fn try_from(stored: StoredAutomation) -> Result<Self, Self::Error> {
        let runner = match (stored.agent, stored.folder, stored.bot) {
            (Some(agent), Some(folder), None) => Runner::Agent { agent, folder },
            (None, None, Some(bot)) => Runner::Bot(bot),
            _ => return Err("an automation runs an agent in a folder, or a bot"),
        };
        Ok(Self {
            id: stored.id,
            name: stored.name,
            task: stored.task,
            schedule: stored.schedule,
            runner,
            machine: stored.machine,
            paused: stored.paused,
            created_at_unix_ms: stored.created_at_unix_ms,
            next_due_unix_ms: stored.next_due_unix_ms,
            records: stored.records,
            next_run_number: stored.next_run_number,
            look_run: stored.look_run,
        })
    }
}

/// The file's shape of an automation, borrowed, in the order earlier builds
/// wrote its fields.
#[derive(Serialize)]
struct WrittenAutomation<'a> {
    id: &'a str,
    name: &'a str,
    task: &'a str,
    schedule: &'a Schedule,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<&'a AgentChoice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<&'a Folder>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bot: Option<&'a BotRun>,
    machine: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    paused: Option<&'a Pause>,
    created_at_unix_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_due_unix_ms: Option<u64>,
    records: &'a [Entry],
    next_run_number: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    look_run: Option<u64>,
}

impl Serialize for Automation {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (agent, folder, bot) = match &self.runner {
            Runner::Agent { agent, folder } => (Some(agent), Some(folder), None),
            Runner::Bot(bot) => (None, None, Some(bot)),
        };
        WrittenAutomation {
            id: &self.id,
            name: &self.name,
            task: &self.task,
            schedule: &self.schedule,
            agent,
            folder,
            bot,
            machine: &self.machine,
            paused: self.paused.as_ref(),
            created_at_unix_ms: self.created_at_unix_ms,
            next_due_unix_ms: self.next_due_unix_ms,
            records: &self.records,
            next_run_number: self.next_run_number,
            look_run: self.look_run,
        }
        .serialize(serializer)
    }
}

/// What the clock asks of an automation whose time came.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Due {
    /// The time the run is for: the last one that passed.
    pub due_unix_ms: u64,
    /// The line of times that passed unrun, when this is not one time
    /// noticed on time.
    pub missed: Option<Entry>,
}

/// How the core came to notice a time (D-15).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Notice {
    /// The first look since the core started.
    Started,
    /// A look after a long gap between ticks: the machine slept.
    AfterGap,
    /// An ordinary tick.
    OnTick,
}

impl Automation {
    /// The agent and folder of an agent automation; none for a bot's.
    pub fn agent_run(&self) -> Option<(&AgentChoice, &Folder)> {
        match &self.runner {
            Runner::Agent { agent, folder } => Some((agent, folder)),
            Runner::Bot(_) => None,
        }
    }

    /// The bot of a bot automation; none for an agent's.
    pub fn bot(&self) -> Option<&BotRun> {
        match &self.runner {
            Runner::Bot(bot) => Some(bot),
            Runner::Agent { .. } => None,
        }
    }

    /// Its own folder under `~/hide/automations`, which it made and which
    /// is registered unlisted: an agent automation's with no project chosen.
    pub fn own_folder(&self) -> Option<&str> {
        self.agent_run()
            .filter(|(_, folder)| folder.default)
            .map(|(_, folder)| folder.path.as_str())
    }

    pub fn runs(&self) -> impl DoubleEndedIterator<Item = &Run> {
        self.records.iter().filter_map(Entry::run)
    }

    pub fn run_mut(&mut self, number: u64) -> Option<&mut Run> {
        self.records.iter_mut().find_map(|entry| match entry {
            Entry::Run(run) if run.number == number => Some(run),
            _ => None,
        })
    }

    /// The run going now (D-14): one at most.
    pub fn active_run(&self) -> Option<&Run> {
        self.runs().find(|run| run.state.active())
    }

    pub fn on(&self) -> bool {
        self.paused.is_none()
    }

    /// Whether a record of it is in use: a run going or closing, or a
    /// conversation opened again, which the cap never drops (B28).
    pub fn in_use(&self) -> bool {
        self.records.iter().any(Entry::held)
    }

    /// A once automation whose one time came and whose run for it ended
    /// (mission-104 O-3): it never runs again on schedule. A manual run of
    /// it going leaves it done; a new time from an edit makes it wait again.
    pub fn done(&self) -> bool {
        self.schedule.is_once()
            && self.on()
            && self.next_due_unix_ms.is_none()
            && !self
                .active_run()
                .is_some_and(|run| run.trigger != Trigger::Manual)
    }

    /// Whether it still has a time to come or a run to finish: what keeps
    /// the daemon from its idle exit (D-19). A done once automation with no
    /// run going has neither.
    pub fn waits(&self) -> bool {
        (self.on() && (self.next_due_unix_ms.is_some() || !self.schedule.is_once()))
            || self.active_run().is_some()
    }

    /// Its next time after the clock or the zone moved: a repeating
    /// schedule's next one from `now`; a once automation's one time in
    /// `zone` while it waits, even one now past, which then runs as missed,
    /// and none once its time was taken, so a done one never runs again.
    pub fn next_time(&self, now: u64, zone: &TimeZone) -> Option<u64> {
        if self.schedule.is_once() {
            return self
                .next_due_unix_ms
                .and_then(|_| self.schedule.once_at(zone));
        }
        self.schedule.next_after(now, zone)
    }

    /// When it was done: the end of its newest run, or when it was made.
    pub fn done_at(&self) -> u64 {
        self.runs()
            .filter_map(|run| run.ended_at_unix_ms)
            .max()
            .unwrap_or(self.created_at_unix_ms)
    }

    /// Stops it for a person to fix (D-12, B23): paused for `reason`, with
    /// no next time until a person turns it on again.
    pub fn stop_for_person(&mut self, reason: PauseReason, at_unix_ms: u64) {
        self.paused = Some(Pause { reason, at_unix_ms });
        self.next_due_unix_ms = None;
    }

    /// Finished runs the operator has not looked at (B1, B14).
    pub fn unseen(&self) -> usize {
        self.runs()
            .filter(|run| run_unseen(run.state, run.seen))
            .count()
    }

    /// Takes the time that came, if one did by `now`, and moves the next one
    /// past `now`. One time noticed on time runs as itself; anything else,
    /// several times, or one noticed late, is a missed line and one run for
    /// all of them (D-15). A once automation's time, once taken, leaves it
    /// none, whatever its wall time reads as in `zone` (mission-104 review S1).
    pub fn take_due(&mut self, now: u64, zone: &TimeZone, notice: Notice) -> Option<Due> {
        let first = self.next_due_unix_ms.filter(|due| *due <= now)?;
        let once = self.schedule.is_once();
        let mut last = first;
        let mut count = 1u32;
        while !once && count < MISSED_COUNT_CAP {
            match self.schedule.next_after(last, zone) {
                Some(next) if next <= now => {
                    last = next;
                    count += 1;
                }
                _ => break,
            }
        }
        self.next_due_unix_ms = if once {
            None
        } else {
            self.schedule.next_after(now, zone)
        };
        let on_time = count == 1 && now.saturating_sub(first) <= LATE_MS;
        let missed = (!on_time).then_some(Entry::Missed {
            first_unix_ms: first,
            last_unix_ms: last,
            count,
            reason: match notice {
                Notice::Started => MissedReason::CoreOff,
                Notice::AfterGap | Notice::OnTick => MissedReason::Asleep,
            },
        });
        Some(Due {
            due_unix_ms: last,
            missed,
        })
    }

    /// A time skipped for `reason` (D-14, D-16): one right after a line
    /// skipped for the same reason joins that line, so a five-minute
    /// schedule's skips do not push its runs and their answers out of the
    /// records; a run or a missed line between starts a new one.
    pub fn skip(&mut self, at_unix_ms: u64, reason: SkipReason) {
        if let Some(Entry::Skipped {
            last_unix_ms,
            count,
            reason: last,
            ..
        }) = self.records.last_mut()
            && *last == reason
        {
            *last_unix_ms = Some(at_unix_ms);
            *count = count.saturating_add(1);
            return;
        }
        self.push(Entry::skipped(at_unix_ms, reason));
    }

    /// Adds a record, dropping the oldest ones past the cap that nothing
    /// holds (B28): the run that waits in Needs You is held too.
    pub fn push(&mut self, entry: Entry) {
        self.records.push(entry);
        let look = self.look_run;
        while self.records.len() > RECORD_CAP {
            let Some(oldest) = self.records.iter().position(|entry| {
                !entry.held() && entry.run().is_none_or(|run| Some(run.number) != look)
            }) else {
                break;
            };
            self.records.remove(oldest);
        }
    }

    /// A new run, its number taken.
    pub fn new_run(&mut self, trigger: Trigger, due: Option<u64>, now: u64) -> u64 {
        self.next_run_number += 1;
        let number = self.next_run_number;
        self.push(Entry::Run(Run {
            number,
            trigger,
            due_unix_ms: due,
            started_at_unix_ms: now,
            ended_at_unix_ms: None,
            state: RunState::Starting,
            attempt: 1,
            reason: None,
            agent_id: None,
            conversation: None,
            answer: None,
            branch: None,
            closing: false,
            seen: false,
            opened: None,
            conversation_missing: false,
            opens: 0,
            ask: None,
            spend: None,
            results: Vec::new(),
            thread: None,
        }));
        number
    }

    /// Keeps `result` as the newest of run `number`'s results: the same View
    /// again moves to newest, once. Past [`RESULT_CAP`] over all the runs
    /// the oldest goes. Whether the list changed.
    pub fn record_result(&mut self, number: u64, result: RunResult) -> bool {
        let Some(run) = self.run_mut(number) else {
            return false;
        };
        if let Some(last) = run.results.last_mut()
            && last.shows_same(&result)
        {
            let changed = last.display_id != result.display_id;
            *last = result;
            return changed;
        }
        run.results.retain(|known| !known.shows_same(&result));
        run.results.push(result);
        self.trim_results();
        true
    }

    /// Drops the oldest results, whichever run holds them, down to
    /// [`RESULT_CAP`].
    fn trim_results(&mut self) {
        loop {
            let total: usize = self.runs().map(|run| run.results.len()).sum();
            if total <= RESULT_CAP {
                return;
            }
            let oldest = self
                .records
                .iter_mut()
                .filter_map(|entry| match entry {
                    Entry::Run(run) if !run.results.is_empty() => Some(run),
                    _ => None,
                })
                .min_by_key(|run| run.results[0].at_unix_ms)
                .expect("over the cap, so a run holds results");
            let dropped = oldest.results.remove(0);
            crate::diagnostic!(serde_json::json!({
                "component": "automations", "kind": "automation.result_dropped",
                "automation": self.id, "total": total, "at_unix_ms": dropped.at_unix_ms,
            }));
        }
    }

    /// The run `number`, refused by the provider for the account's usage
    /// limit after it started, becomes the skipped line a time at the limit
    /// is before it starts (D-16): one record for both, which the screen and
    /// the phone draw one way, and which the next run's prompt passes over.
    pub fn skip_run(&mut self, number: u64, at_unix_ms: u64) {
        let Some((agent, _)) = self.agent_run() else {
            return;
        };
        let agent = agent.kind.clone();
        if let Some(entry) = self
            .records
            .iter_mut()
            .find(|entry| matches!(entry, Entry::Run(run) if run.number == number))
        {
            *entry = Entry::skipped(at_unix_ms, SkipReason::UsageLimit { agent });
        }
    }

    /// The run's first prompt (D-10, B13): the task, the line that asks for
    /// its result as a View, then the last finished run's time and result
    /// and, when it finished the task, its last answer. Hide's own lines are
    /// in `language`, the operator's, since they join the operator's task.
    pub fn prompt(&self, before: u64, zone: &TimeZone, language: InterfaceLanguage) -> String {
        let last = self
            .runs()
            .rev()
            .find(|run| run.number < before && run.finished());
        let Some(last) = last else {
            return format!("{}\n\n{}", self.task, result_line(language));
        };
        let when = local_minute(last.started_at_unix_ms, zone);
        let result = ended_words(last, language);
        let header = match language {
            InterfaceLanguage::English => format!("[Last run · {when} · {result}]"),
            InterfaceLanguage::Korean => format!("[지난 회차 · {when} · {result}]"),
            InterfaceLanguage::Japanese => format!("[前回 · {when} · {result}]"),
            InterfaceLanguage::SimplifiedChinese => format!("[上次运行 · {when} · {result}]"),
        };
        let mut prompt = format!("{}\n\n{}\n\n{header}", self.task, result_line(language));
        if let Some(answer) = last
            .answer
            .as_deref()
            .filter(|_| last.state == RunState::Succeeded)
        {
            prompt.push('\n');
            prompt.push_str(answer);
        }
        prompt
    }

    /// The branch of a run's own worktree.
    pub fn run_branch(&self, run: u64) -> String {
        format!("automation/{}-r{run}", self.id)
    }
}

/// The intent of an attempt's start: the same for the same attempt, so a
/// start asked again, by a restarted core or after a start that stopped
/// partway, is the spawn it was (B36, engineering 11).
pub fn attempt_intent(automation: &str, run: u64, attempt: u32) -> String {
    format!("automation-{automation}-r{run}-a{attempt}")
}

/// The intent of a finished run's conversation opened again, the `number`th
/// time (B17, B18).
pub fn open_intent(automation: &str, run: u64, number: u32) -> String {
    format!("automation-{automation}-r{run}-o{number}")
}

/// The code of a run that went while an earlier build moved the core to
/// another machine,
/// and of the pause it leaves (`PauseReason::MachineChanged`).
pub const MACHINE_CHANGED: &str = "automation_machine_changed";

/// A failure's code, cut to what a run keeps.
pub fn reason_code(code: &str) -> String {
    code.chars().take(REASON_CAP).collect()
}

/// A wall time to the minute in `zone`, as the next run's prompt writes it.
pub fn local_minute(unix_ms: u64, zone: &TimeZone) -> String {
    i64::try_from(unix_ms)
        .ok()
        .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
        .map(|at| {
            at.to_zoned(zone.clone())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// `12-04`: the day `unix_ms` falls on in `zone`, as an automation's post
/// names it in its title (PRD bot-automation D-16).
pub fn local_day(unix_ms: u64, zone: &TimeZone) -> String {
    i64::try_from(unix_ms)
        .ok()
        .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
        .map(|at| at.to_zoned(zone.clone()).strftime("%m-%d").to_string())
        .unwrap_or_default()
}

/// What a bot automation's post hands the bot's agent in place of its
/// visible words (PRD bot-automation D-19, B10): the task, then Hide's one
/// line naming the automation, the run, the last run's thread and the
/// project it chose, as a chip reads, and the rule that nobody watches, so
/// what the operator decides goes to a question card. In `language`, the
/// operator's, since it joins the operator's task.
pub fn bot_prompt(
    task: &str,
    name: &str,
    run: u64,
    previous: Option<u64>,
    project: Option<&crate::model::DeskMention>,
    language: InterfaceLanguage,
) -> String {
    let project = project
        .map(|chip| format!(" · @project({} {})", chip.id, chip.name))
        .unwrap_or_default();
    let (head, last, rule) = match language {
        InterfaceLanguage::English => (
            format!("[Automation \"{name}\" · run {run}"),
            previous.map(|thread| format!(" · last run's thread #{thread}")),
            "An automation wrote this post at its time and nobody is watching: do not wait for a person, and ask what the operator has to decide with a question card (`hide thread ask`).",
        ),
        InterfaceLanguage::Korean => (
            format!("[자동화 \"{name}\" · {run}번째 회차"),
            previous.map(|thread| format!(" · 지난 회차 스레드 #{thread}")),
            "정해 둔 시간에 자동화가 쓴 글이고 지켜보는 사람이 없어요. 사람을 기다리지 말고, 운영자가 정해야 할 것은 확인 카드(`hide thread ask`)로 물어보세요.",
        ),
        InterfaceLanguage::Japanese => (
            format!("[自動化「{name}」· {run}回目"),
            previous.map(|thread| format!(" · 前回のスレッド #{thread}")),
            "決めた時刻に自動化が書いた投稿で、見ている人はいません。人を待たず、オペレーターが決めることは確認カード(`hide thread ask`)で聞いてください。",
        ),
        InterfaceLanguage::SimplifiedChinese => (
            format!("[自动化“{name}”· 第 {run} 次运行"),
            previous.map(|thread| format!(" · 上次运行的话题 #{thread}")),
            "这是自动化在设定时间写的帖子,没有人在看:不要等人,需要操作者决定的事用确认卡片(`hide thread ask`)来问。",
        ),
    };
    format!(
        "{task}\n\n{head}{}{project}]\n{rule}",
        last.unwrap_or_default()
    )
}

/// The first paragraph of an answer, cut to the cap (D-10).
pub fn answer_paragraph(text: &str) -> Option<String> {
    let paragraph = text.trim().split("\n\n").next().unwrap_or_default().trim();
    if paragraph.is_empty() {
        return None;
    }
    Some(paragraph.chars().take(ANSWER_CAP).collect())
}

/// What the form or the CLI sends to make an automation (B4, B9).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub name: String,
    pub task: String,
    pub schedule: Asked,
    /// The agent an agent automation runs; a bot automation's override of
    /// its bot's agent is `bot.agent`, and this is left out.
    #[serde(default)]
    pub agent: Option<AgentChoice>,
    /// A project's folder on this machine; none works in the automation's
    /// own folder (D-08). An agent automation's alone.
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub worktree: bool,
    /// Make it and start a manual run (B8).
    #[serde(default)]
    pub run_now: bool,
    /// The example the form started from, counted in the usage statistics
    /// only; none for an empty form or `hide automation add`.
    #[serde(default)]
    pub example: Option<Example>,
    /// The bot its times write to (PRD bot-automation B1): a bot automation
    /// takes no folder or worktree.
    #[serde(default)]
    pub bot: Option<BotRun>,
}

/// The automation screen's examples (B4).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Example {
    Report,
    Briefing,
    Ci,
}

/// What an edit changes (B26); a field it leaves out stays.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Changes {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub task: Option<String>,
    #[serde(default)]
    pub schedule: Option<Asked>,
    #[serde(default)]
    pub agent: Option<AgentChoice>,
    /// `Some(None)` moves it to its own folder.
    #[serde(default, with = "double_option")]
    pub folder: Option<Option<String>>,
    #[serde(default)]
    pub worktree: Option<bool>,
    /// `Some(bot)` makes it write to that bot with what its posts take
    /// (PRD bot-automation B4, B17); `Some(None)` makes it run an agent
    /// again, which `agent` then names.
    #[serde(default, with = "double_option")]
    pub bot: Option<Option<BotRun>>,
}

mod double_option {
    use serde::{Deserialize, Deserializer};
    pub fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
        deserializer: D,
    ) -> Result<Option<Option<T>>, D::Error> {
        Option::<T>::deserialize(deserializer).map(Some)
    }
}

/// One call on the automations, from the CLI (`hide automation`, answered)
/// or a window's event (B10). `id` is an automation's id or its exact name.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "call", rename_all = "snake_case", deny_unknown_fields)]
pub enum Call {
    Add(Draft),
    Edit {
        id: String,
        #[serde(flatten)]
        changes: Changes,
    },
    Pause {
        id: String,
    },
    Resume {
        id: String,
    },
    /// Run now (B19).
    Run {
        id: String,
    },
    Remove {
        id: String,
    },
    /// End a run going now (B16).
    RunStop {
        id: String,
        run: u64,
    },
    /// Open a finished run's conversation again (B17).
    RunOpen {
        id: String,
        run: u64,
    },
    /// A window shows the run's terminal in the automation screen (`on`), or
    /// no longer does: a terminal on screen is not closed (B15).
    RunViewing {
        id: String,
        run: u64,
        on: bool,
        /// With `on` false, the pane the operator was on before the screen
        /// gave the run's pane the focus: it takes the focus back unless
        /// something since moved it off the run's pane (operator decision
        /// 2026-11-21).
        #[serde(default)]
        restore: Option<String>,
    },
    /// The operator pressed a result row of the run's screen: that View, by
    /// the row's `key` (`RunResult::key`), opens on the run's desk, in front
    /// (operator choice 2026-11-24).
    RunResultOpen {
        id: String,
        run: u64,
        key: String,
    },
    /// The operator looked at the automation's runs (B11).
    Seen {
        id: String,
    },
    /// The operator opened a once automation's ended run where the
    /// automation screen cannot say it shows it, on the phone: its line in
    /// Needs You goes, if that run is still the one it names (mission-104
    /// review m6).
    LookSeen {
        id: String,
        run: u64,
    },
    List,
    Show {
        id: String,
    },
    /// What a schedule reads as and when it runs next, and the own folder
    /// an automation of `name` works in, for the form (B5, B6).
    Preview {
        schedule: Asked,
        #[serde(default)]
        name: String,
    },
}

/// The book: every automation of this core, and the agent last chosen,
/// which the form starts from (D-07).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stored {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub automations: Vec<Automation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_choice: Option<AgentChoice>,
    /// What runs left to close, oldest first (D-13, D-18, engineering 14).
    /// Kept in the book, so a close that failed or that a restart cut off is
    /// finished later, and a removed automation's runs still close.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cleanups: Vec<Cleanup>,
    /// The book before this one could not be read and was set aside: the
    /// screen says so above the table until the operator makes an
    /// automation again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unreadable: Option<Unreadable>,
}

/// A book that could not be read, kept beside the store under `file` (its
/// name in the state folder) rather than written over; `file` is the store's
/// own name when it could not be set aside either.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unreadable {
    pub file: String,
    pub at_unix_ms: u64,
}

/// A run's terminals to close and its own worktree to release after them,
/// one per run and machine at a time. The terminals are named by the
/// intents of the starts that made them, so a start that stopped partway,
/// which has a pane and no agent, is closed like one whose agent registered;
/// a pane that no longer runs the terminal its start recorded is left alone.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cleanup {
    pub automation: String,
    pub run: u64,
    /// The node id of the machine whose engine holds the terminals and the
    /// worktree. Only that machine's core closes it: one the book brought
    /// from another machine (an earlier build's core move) stays, named,
    /// for that machine.
    #[serde(default)]
    pub machine: String,
    pub intents: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<RunWorktree>,
    /// Failed tries so far, which space the next one out.
    #[serde(default)]
    pub tries: u32,
    #[serde(default)]
    pub next_at_unix_ms: u64,
    /// Moves when more is added, so a try that began before keeps it.
    #[serde(default)]
    pub generation: u64,
}

/// A run's own worktree: the branch of the project at `repo`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunWorktree {
    pub repo: String,
    pub branch: String,
}

/// An empty book of this build's schema, which is what a new file says.
impl Default for Stored {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            automations: Vec::new(),
            last_choice: None,
            cleanups: Vec::new(),
            unreadable: None,
        }
    }
}

impl Stored {
    pub fn find(&self, key: &str) -> Option<&Automation> {
        self.automations
            .iter()
            .find(|automation| automation.id == key)
            .or_else(|| {
                let mut named = self
                    .automations
                    .iter()
                    .filter(|automation| automation.name == key);
                named.next().filter(|_| named.next().is_none())
            })
    }

    pub fn position(&self, key: &str) -> Option<usize> {
        let id = self.find(key)?.id.clone();
        self.automations
            .iter()
            .position(|automation| automation.id == id)
    }

    /// Whether any automation still has a time to come, which keeps the
    /// daemon from its idle exit (D-19).
    pub fn any_on(&self) -> bool {
        self.automations.iter().any(Automation::waits)
    }

    /// The done once automation a create at the cap drops (mission-104
    /// O-5): one the operator opened before one that waits in Needs You,
    /// then the one done first; never one in use (a manual run going, a
    /// conversation opened again), so none when every done one is.
    pub fn oldest_done(&self) -> Option<usize> {
        self.automations
            .iter()
            .enumerate()
            .filter(|(_, automation)| automation.done() && !automation.in_use())
            .min_by_key(|(_, automation)| (automation.look_run.is_some(), automation.done_at()))
            .map(|(index, _)| index)
    }

    /// Adds what a run leaves to close on `machine`, `now`: to the run's
    /// waiting close there when it has one, so a run has one per machine;
    /// past the cap the oldest goes.
    pub fn clean_up(
        &mut self,
        automation: &str,
        run: u64,
        machine: &str,
        intents: Vec<String>,
        worktree: Option<RunWorktree>,
        now: u64,
    ) {
        if let Some(cleanup) = self.cleanups.iter_mut().find(|cleanup| {
            cleanup.automation == automation && cleanup.run == run && cleanup.machine == machine
        }) {
            for intent in intents {
                if !cleanup.intents.contains(&intent) {
                    cleanup.intents.push(intent);
                }
            }
            if worktree.is_some() {
                cleanup.worktree = worktree;
            }
            cleanup.next_at_unix_ms = now;
            cleanup.generation += 1;
            return;
        }
        self.cleanups.push(Cleanup {
            automation: automation.to_owned(),
            run,
            machine: machine.to_owned(),
            intents,
            worktree,
            tries: 0,
            next_at_unix_ms: now,
            generation: 0,
        });
        while self.cleanups.len() > CLEANUP_CAP {
            let dropped = self.cleanups.remove(0);
            crate::diagnostic!(serde_json::json!({
                "component": "automations", "kind": "automation.cleanup_dropped",
                "automation": dropped.automation, "run": dropped.run,
                "intents": dropped.intents, "tries": dropped.tries,
            }));
        }
    }
}

/// The `automations` snapshot section (PRD automations D-02, D-20): every
/// automation as the table, the detail and the phone draw it, its records
/// newest first, and what the form starts from. Its own revisioned section.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct AutomationsSnapshot {
    pub items: Vec<AutomationSnapshot>,
    /// Finished runs not looked at, over every automation: the sidebar row's
    /// number (B1).
    pub unseen: usize,
    /// The agent last chosen, the form's default (D-07).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_choice: Option<AgentChoice>,
    /// The zone the schedules are read in, by its IANA name (B6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    /// `~/hide/automations` on this machine, which the form names under its
    /// default folder (B5).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own_folder_root: Option<String>,
    /// The book before could not be read and was set aside under this file
    /// name in the state folder: one line above the table.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unreadable: Option<Unreadable>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AutomationSnapshot {
    pub id: String,
    pub name: String,
    pub task: String,
    /// As the operator chose it, which the form opens on.
    pub schedule: Schedule,
    /// The choice it reads as (B6).
    pub reads_as: Schedule,
    /// None while it is paused, and for a once automation once its run
    /// started.
    pub next_run_at_unix_ms: Option<u64>,
    /// The agent its runs start; a bot automation's is what its next post
    /// takes, its own pick or its bot's settings (PRD bot-automation B4).
    pub agent: AgentChoice,
    /// An agent automation's folder; none for a bot automation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<Folder>,
    /// A bot automation's bot and its own picks (PRD bot-automation B1,
    /// B4), its project as its folder, as an agent automation's folder is
    /// shown, or as the id the book keeps once no project has it; none for
    /// an agent automation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bot: Option<BotRun>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused: Option<Pause>,
    /// A run goes now: [지금 실행] is refused (B19).
    pub running: bool,
    /// A once automation whose one time came and whose run for it ended: it
    /// never runs again on schedule (mission-104 O-3, `Automation::done`).
    pub done: bool,
    /// The run whose end waits in the operator's Needs You until a window
    /// shows it (mission-104 O-4): the scope's `automation_looks` names the
    /// automation, and the run carries its answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look_run: Option<u64>,
    pub unseen: usize,
    /// What the runs its records keep spent together, and how many of them
    /// the ledger read (B39); absent while it read none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent_spend: Option<RecentSpend>,
    /// Newest first.
    pub records: Vec<RecordSnapshot>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
pub struct RecentSpend {
    #[serde(flatten)]
    pub spend: Spend,
    pub runs: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RecordSnapshot {
    /// Boxed: a run's snapshot is several times a skip's or a miss's.
    Run(Box<RunSnapshot>),
    /// From `at_unix_ms` to `last_unix_ms`, `count` times in a row.
    Skipped {
        at_unix_ms: u64,
        last_unix_ms: u64,
        count: u32,
        reason: SkipReason,
    },
    Missed {
        first_unix_ms: u64,
        last_unix_ms: u64,
        count: u32,
        reason: MissedReason,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RunSnapshot {
    pub number: u64,
    pub trigger: Trigger,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_unix_ms: Option<u64>,
    pub started_at_unix_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at_unix_ms: Option<u64>,
    pub state: RunState,
    pub attempt: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The terminal the screen shows for the run: its agent's pane while it
    /// runs or its terminal is still open, else the pane of its
    /// conversation opened again (B16, B17).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pane_id: Option<String>,
    /// Its conversation is open again: "이어서 대화 중" (B17).
    pub opened: bool,
    /// Its conversation can be opened again.
    pub resumable: bool,
    pub conversation_missing: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub seen: bool,
    /// What its conversation spent (B39); absent until the ledger read it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spend: Option<Spend>,
    /// The agent's last answer, one paragraph, while a window shows the run:
    /// the run screen's summary beside a terminal whose agent opened nothing
    /// (operator decision 2026-11-21); and on the run whose end waits in
    /// Needs You (`look_run`), whose line quotes it. Only those carry it, so
    /// the section does not grow by a paragraph for each of its runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// What the run's agent opened for the operator, newest first, while a
    /// window shows the run, as `answer` rides: the run screen's 결과.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub results: Vec<ResultSnapshot>,
    /// Its agent opened something for the operator, which put the run in
    /// Needs You (B15): said for every run, shown or not, so the 태스크
    /// list knows which runs came to Needs You without carrying their 결과.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_results: bool,
    /// The thread a bot automation's run posted and its state now (PRD
    /// bot-automation B13).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<RunThread>,
}

/// A bot automation's run's thread as its mark reads it: its state now,
/// none once the thread is gone (the cap took it, or its bot was deleted),
/// and the bot whose room it is in.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct RunThread {
    pub number: u64,
    pub bot: String,
    pub state: Option<crate::model::DeskThreadState>,
}

/// One row of a run's 결과: the View's kind and name, and the `key` a press
/// on it names it by (`RunResult::key`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ResultSnapshot {
    pub key: String,
    pub kind: crate::view_layout::DisplayKind,
    pub label: String,
}

/// What the section reads of the runtime besides the book.
pub struct SectionReads<'a> {
    pub run_pane: &'a dyn Fn(&Run) -> Option<String>,
    pub opened_pane: &'a dyn Fn(&Opened) -> Option<String>,
    pub shown: &'a dyn Fn(&str, u64) -> bool,
    pub bot_agent: &'a dyn Fn(&BotRun) -> AgentChoice,
    /// A registered project's folder by the id the book keeps.
    pub project_folder: &'a dyn Fn(&str) -> Option<String>,
    pub thread_state: &'a dyn Fn(u64) -> Option<crate::model::DeskThreadState>,
}

impl AutomationsSnapshot {
    /// The section of `book`, each run's terminal named by `run_pane`, each
    /// opened conversation's by `opened_pane`, and the answer and results of
    /// each run `shown` names (automation id, run number); a bot
    /// automation's agent as `bot_agent` reads what its next post takes,
    /// and its runs' threads as `thread_state` reads each now.
    pub fn of(
        book: &Stored,
        zone: &TimeZone,
        own_folder_root: Option<String>,
        reads: SectionReads<'_>,
    ) -> Self {
        let SectionReads {
            run_pane,
            opened_pane,
            shown,
            bot_agent,
            project_folder,
            thread_state,
        } = reads;
        let items: Vec<AutomationSnapshot> = book
            .automations
            .iter()
            .map(|automation| AutomationSnapshot {
                id: automation.id.clone(),
                name: automation.name.clone(),
                task: automation.task.clone(),
                schedule: automation.schedule.clone(),
                reads_as: automation.schedule.meaning().reads_as,
                next_run_at_unix_ms: automation.next_due_unix_ms,
                agent: match &automation.runner {
                    Runner::Agent { agent, .. } => agent.clone(),
                    Runner::Bot(bot) => bot_agent(bot),
                },
                folder: automation.agent_run().map(|(_, folder)| folder.clone()),
                bot: automation.bot().map(|bot| BotRun {
                    project: bot
                        .project
                        .as_ref()
                        .map(|id| project_folder(id).unwrap_or_else(|| id.clone())),
                    ..bot.clone()
                }),
                paused: automation.paused,
                running: automation.active_run().is_some(),
                done: automation.done(),
                look_run: automation.look_run,
                unseen: automation.unseen(),
                recent_spend: automation.runs().filter_map(|run| run.spend).fold(
                    None,
                    |total: Option<RecentSpend>, spend| {
                        let mut total = total.unwrap_or_default();
                        total.spend.add(spend);
                        total.runs += 1;
                        Some(total)
                    },
                ),
                records: automation
                    .records
                    .iter()
                    .rev()
                    .map(|entry| match entry {
                        Entry::Run(run) => RecordSnapshot::Run(Box::new(RunSnapshot {
                            number: run.number,
                            trigger: run.trigger,
                            due_unix_ms: run.due_unix_ms,
                            started_at_unix_ms: run.started_at_unix_ms,
                            ended_at_unix_ms: run.ended_at_unix_ms,
                            state: run.state,
                            attempt: run.attempt,
                            reason: run.reason.clone(),
                            pane_id: run_pane(run)
                                .or_else(|| run.opened.as_ref().and_then(opened_pane)),
                            opened: run.opened.is_some(),
                            resumable: run.finished() && run.conversation.is_some(),
                            conversation_missing: run.conversation_missing,
                            branch: run.branch.clone(),
                            seen: run.seen,
                            spend: run.spend,
                            answer: (shown(&automation.id, run.number)
                                || automation.look_run == Some(run.number))
                            .then(|| run.answer.clone())
                            .flatten(),
                            results: if shown(&automation.id, run.number) {
                                run.results
                                    .iter()
                                    .rev()
                                    .map(|result| ResultSnapshot {
                                        key: result.key(),
                                        kind: result.kept.kind,
                                        label: result.kept.label.clone(),
                                    })
                                    .collect()
                            } else {
                                Vec::new()
                            },
                            has_results: !run.results.is_empty(),
                            thread: run.thread.as_ref().map(|post| RunThread {
                                number: post.number,
                                bot: post.bot.clone(),
                                state: thread_state(post.number),
                            }),
                        })),
                        Entry::Skipped {
                            at_unix_ms,
                            last_unix_ms,
                            count,
                            reason,
                        } => RecordSnapshot::Skipped {
                            at_unix_ms: *at_unix_ms,
                            last_unix_ms: last_unix_ms.unwrap_or(*at_unix_ms),
                            count: *count,
                            reason: reason.clone(),
                        },
                        Entry::Missed {
                            first_unix_ms,
                            last_unix_ms,
                            count,
                            reason,
                        } => RecordSnapshot::Missed {
                            first_unix_ms: *first_unix_ms,
                            last_unix_ms: *last_unix_ms,
                            count: *count,
                            reason: *reason,
                        },
                    })
                    .collect(),
            })
            .collect();
        Self {
            unseen: items.iter().map(|item| item.unseen).sum(),
            items,
            last_choice: book.last_choice.clone(),
            zone: zone.iana_name().map(str::to_owned),
            own_folder_root,
            unreadable: book.unreadable.clone(),
        }
    }
}

pub(crate) fn encode(stored: &Stored) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(stored).map_err(|error| error.to_string())
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Stored, String> {
    let mut stored: Stored = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    if stored.schema_version > SCHEMA_VERSION {
        return Err(format!(
            "schema {} is newer than this build reads",
            stored.schema_version
        ));
    }
    stored.schema_version = SCHEMA_VERSION;
    stored.automations.truncate(AUTOMATION_CAP);
    for automation in &mut stored.automations {
        let excess = automation.records.len().saturating_sub(RECORD_CAP);
        automation.records.drain(..excess);
        automation.trim_results();
    }
    let excess = stored.cleanups.len().saturating_sub(CLEANUP_CAP);
    stored.cleanups.drain(..excess);
    Ok(stored)
}

/// The checked name, task and agent of a draft or an edit; the reason code
/// when one is refused (B7, B10).
pub fn checked_name(name: &str) -> Result<String, &'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Err("automation_name_missing");
    }
    if name.chars().count() > NAME_CAP || name.chars().any(char::is_control) {
        return Err("automation_name_invalid");
    }
    Ok(name.to_owned())
}

pub fn checked_task(task: &str) -> Result<String, &'static str> {
    let task = task.trim();
    if task.is_empty() {
        return Err("automation_task_missing");
    }
    if task.len() > TASK_CAP {
        return Err("automation_task_too_long");
    }
    Ok(task.to_owned())
}

pub fn checked_agent(agent: &AgentChoice) -> Result<AgentChoice, &'static str> {
    let kind = hide_agent_adapter::start_kind(&agent.kind).ok_or("automation_agent_unknown")?;
    let field = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| {
                if value.len() > 128 || value.chars().any(char::is_control) {
                    Err("automation_agent_unknown")
                } else {
                    Ok(value.to_owned())
                }
            })
            .transpose()
    };
    Ok(AgentChoice {
        kind: kind.to_owned(),
        profile: field(&agent.profile)?,
        model: field(&agent.model)?,
        effort: field(&agent.effort)?,
    })
}

/// A short id unlike every id in `taken`, from the time it was made.
pub fn new_id(now: u64, taken: &[&str]) -> String {
    let mut seed = now;
    loop {
        let id = base36(seed % 36u64.pow(6));
        let id = format!("{id:0>6}");
        if !taken.contains(&id.as_str()) {
            return id;
        }
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    }
}

fn base36(mut value: u64) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    loop {
        out.push(DIGITS[(value % 36) as usize]);
        value /= 36;
        if value == 0 {
            break;
        }
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// What stands in an own folder's name for the id an automation gets only
/// when it is made, in the folder the form shows (B5).
pub const ID_TO_COME: &str = "…";

/// The automation's own folder's name, `<name>-<id>` (D-08): the name with
/// what no system takes in a folder name left out, so two automations of the
/// same name never share one.
pub fn own_folder_name(name: &str, id: &str) -> String {
    let mut slug = String::new();
    for character in name.trim().chars() {
        if character.is_whitespace() {
            if !slug.ends_with('-') {
                slug.push('-');
            }
        } else if !character.is_control() && !"<>:\"/\\|?*.".contains(character) {
            slug.push(character);
        }
        if slug.chars().count() >= 40 {
            break;
        }
    }
    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        id.to_owned()
    } else {
        format!("{slug}-{id}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: u64 = 3_600_000;

    fn seoul() -> TimeZone {
        TimeZone::get("Asia/Seoul").unwrap()
    }

    fn at(text: &str) -> u64 {
        let local: jiff::civil::DateTime = text.parse().unwrap();
        u64::try_from(
            seoul()
                .to_ambiguous_zoned(local)
                .compatible()
                .unwrap()
                .timestamp()
                .as_millisecond(),
        )
        .unwrap()
    }

    /// What a section reads besides the book in a test: no pane, no bot, no thread, and the runs `shown` names.
    fn reads<'a>(shown: &'a dyn Fn(&str, u64) -> bool) -> SectionReads<'a> {
        SectionReads {
            run_pane: &|_| None,
            opened_pane: &|_| None,
            shown,
            bot_agent: &|_| AgentChoice::default(),
            project_folder: &|_| None,
            thread_state: &|_| None,
        }
    }

    fn automation(schedule: Schedule, now: u64) -> Automation {
        Automation {
            id: "abc123".into(),
            name: "이슈 정리".into(),
            task: "새 이슈를 정리해줘".into(),
            next_due_unix_ms: schedule.next_after(now, &seoul()),
            schedule,
            runner: Runner::Agent {
                agent: AgentChoice {
                    kind: "claude".into(),
                    ..AgentChoice::default()
                },
                folder: Folder {
                    path: "/home/me/hide/automations/x".into(),
                    default: true,
                    worktree: false,
                },
            },
            machine: "node".into(),
            paused: None,
            created_at_unix_ms: now,
            records: Vec::new(),
            next_run_number: 0,
            look_run: None,
        }
    }

    fn daily(time: &str) -> Schedule {
        Schedule::Daily {
            time: Clock::parse(time).unwrap(),
        }
    }

    fn hourly() -> Schedule {
        Schedule::Cron {
            expr: "0 * * * *".into(),
        }
    }

    /// B12: the clock moving past a time hands it over once, on time, and
    /// moves the next time a day on.
    #[test]
    fn a_time_noticed_on_time_runs_as_itself_once() {
        let mut automation = automation(daily("09:00"), at("2026-11-19T08:00"));
        let zone = seoul();
        assert_eq!(
            automation.take_due(at("2026-11-19T08:59"), &zone, Notice::OnTick),
            None
        );
        let due = automation
            .take_due(at("2026-11-19T09:00:01"), &zone, Notice::OnTick)
            .unwrap();
        assert_eq!(due.due_unix_ms, at("2026-11-19T09:00"));
        assert_eq!(due.missed, None);
        assert_eq!(automation.next_due_unix_ms, Some(at("2026-11-20T09:00")));
        assert_eq!(
            automation.take_due(at("2026-11-19T09:00:02"), &zone, Notice::OnTick),
            None,
            "the same time is not handed over twice"
        );
    }

    /// B20, D-15: a core off from yesterday 10:00 to today 08:30 with an
    /// hourly automation writes one line for 23 times and runs once.
    #[test]
    fn times_missed_while_the_core_was_off_are_one_line_and_one_run() {
        let mut automation = automation(hourly(), at("2026-11-18T09:30"));
        let due = automation
            .take_due(at("2026-11-19T08:30"), &seoul(), Notice::Started)
            .unwrap();
        assert_eq!(due.due_unix_ms, at("2026-11-19T08:00"));
        assert_eq!(
            due.missed,
            Some(Entry::Missed {
                first_unix_ms: at("2026-11-18T10:00"),
                last_unix_ms: at("2026-11-19T08:00"),
                count: 23,
                reason: MissedReason::CoreOff,
            })
        );
        assert_eq!(automation.next_due_unix_ms, Some(at("2026-11-19T09:00")));
    }

    /// D-16: a week asleep under a five-minute schedule is still one line
    /// and one run, its times counted.
    #[test]
    fn a_week_missed_every_five_minutes_is_one_line_and_one_run() {
        let mut automation = automation(
            Schedule::EveryMinutes { minutes: 5 },
            at("2026-11-12T08:58"),
        );
        let due = automation
            .take_due(at("2026-11-19T09:02"), &seoul(), Notice::AfterGap)
            .unwrap();
        assert_eq!(due.due_unix_ms, at("2026-11-19T09:00"));
        assert_eq!(
            due.missed,
            Some(Entry::Missed {
                first_unix_ms: at("2026-11-12T09:00"),
                last_unix_ms: at("2026-11-19T09:00"),
                count: 7 * 24 * 12 + 1,
                reason: MissedReason::Asleep,
            })
        );
        assert_eq!(automation.next_due_unix_ms, Some(at("2026-11-19T09:05")));
    }

    /// One time noticed long after it came, as after a sleep, is missed too.
    #[test]
    fn one_time_noticed_late_after_a_sleep_is_a_missed_line() {
        let mut automation = automation(daily("09:00"), at("2026-11-19T08:00"));
        let due = automation
            .take_due(at("2026-11-19T11:00"), &seoul(), Notice::AfterGap)
            .unwrap();
        assert_eq!(
            due.missed,
            Some(Entry::Missed {
                first_unix_ms: at("2026-11-19T09:00"),
                last_unix_ms: at("2026-11-19T09:00"),
                count: 1,
                reason: MissedReason::Asleep,
            })
        );
    }

    /// B28: past 50 records the oldest finished one goes; a run still
    /// going and a run whose conversation is open stay.
    #[test]
    fn the_record_cap_drops_the_oldest_finished_record_and_keeps_open_runs() {
        let now = at("2026-11-19T08:00");
        let mut automation = automation(hourly(), now);
        let open = automation.new_run(Trigger::Manual, None, now);
        let run = automation.run_mut(open).unwrap();
        run.state = RunState::Succeeded;
        run.opened = Some(Opened::default());
        for index in 0..60 {
            automation.push(Entry::skipped(
                now + index * HOUR,
                SkipReason::PreviousRunning,
            ));
        }
        assert_eq!(automation.records.len(), RECORD_CAP);
        assert!(automation.run_mut(open).is_some(), "an open run is kept");
        assert_eq!(
            automation.records[1],
            Entry::skipped(now + 11 * HOUR, SkipReason::PreviousRunning),
            "the oldest skips went first"
        );
    }

    /// D-14, D-16: times skipped in a row for one reason are one line with
    /// their count and first and last time; a run between, or another
    /// reason, starts a new line.
    #[test]
    fn skips_in_a_row_for_one_reason_are_one_line() {
        let now = at("2026-11-19T14:00");
        let mut automation = automation(Schedule::EveryMinutes { minutes: 5 }, now);
        let limit = || SkipReason::UsageLimit {
            agent: "claude".into(),
        };
        for index in 0..60 {
            automation.skip(now + index * 5 * 60_000, limit());
        }
        automation.skip(now + 300 * 60_000, SkipReason::PreviousRunning);
        automation.new_run(Trigger::Scheduled, None, now + 305 * 60_000);
        automation.skip(now + 310 * 60_000, SkipReason::PreviousRunning);
        assert_eq!(
            automation.records,
            [
                Entry::Skipped {
                    at_unix_ms: now,
                    last_unix_ms: Some(at("2026-11-19T18:55")),
                    count: 60,
                    reason: limit(),
                },
                Entry::skipped(now + 300 * 60_000, SkipReason::PreviousRunning),
                automation.records[2].clone(),
                Entry::skipped(now + 310 * 60_000, SkipReason::PreviousRunning),
            ]
        );
        assert!(matches!(automation.records[2], Entry::Run(_)));
    }

    /// B13: the first run gets the task and the result line; the next one
    /// also the last run's time, result and the answer it finished with.
    #[test]
    fn a_runs_prompt_carries_the_last_runs_time_result_and_answer() {
        let zone = seoul();
        let now = at("2026-11-19T09:00");
        let mut automation = automation(daily("09:00"), now);
        let first = automation.new_run(Trigger::Scheduled, Some(now), now);
        assert_eq!(
            automation.prompt(first, &zone, InterfaceLanguage::Korean),
            "새 이슈를 정리해줘\n\n[결과] 결과를 만들었으면 HTML 페이지나 URL은 `hide browser open <경로>`로, 그 밖의 파일은 `hide file open <경로>`로 보여 줘. 만들 게 없으면 그냥 끝내."
        );
        let run = automation.run_mut(first).unwrap();
        run.state = RunState::Succeeded;
        run.answer = answer_paragraph("새 이슈 3개를 정리했어요.\n\n자세한 내용은 아래.");
        let second = automation.new_run(Trigger::Scheduled, Some(now + 24 * HOUR), now);
        assert!(
            automation
                .prompt(second, &zone, InterfaceLanguage::Korean)
                .ends_with(
                    "끝내.\n\n[지난 회차 · 2026-11-19 09:00 · 성공]\n새 이슈 3개를 정리했어요."
                )
        );
        assert_eq!(
            automation.prompt(second, &zone, InterfaceLanguage::English),
            "새 이슈를 정리해줘\n\n[Result] If you made a result, show an HTML page or a URL with `hide browser open <path>` and any other file with `hide file open <path>`. If there is nothing to make, just finish.\n\n[Last run · 2026-11-19 09:00 · Succeeded]\n새 이슈 3개를 정리했어요.",
            "Hide's own lines follow the operator's language; the task and the answer stay as written"
        );
        let run = automation.run_mut(second).unwrap();
        run.state = RunState::Failed;
        run.attempt = 3;
        let third = automation.new_run(Trigger::Manual, None, now);
        assert!(
            automation
                .prompt(third, &zone, InterfaceLanguage::Korean)
                .ends_with("[지난 회차 · 2026-11-19 09:00 · 실패 · 3번 시도]"),
            "a failed run passes on no answer"
        );
    }

    /// D-16: a run the provider refused for the usage limit after it
    /// started is the same skipped line as a time at the limit before it
    /// starts, and the next run's prompt passes over both; a run that went
    /// while the core moved says so to the next one.
    #[test]
    fn a_run_refused_for_the_limit_is_a_skipped_line_like_a_time_at_the_limit() {
        let zone = seoul();
        let now = at("2026-11-19T09:00");
        let mut automation = automation(daily("09:00"), now);
        let moved = automation.new_run(Trigger::Scheduled, Some(now), now);
        let run = automation.run_mut(moved).unwrap();
        run.state = RunState::Stopped;
        run.reason = Some(MACHINE_CHANGED.into());
        let refused = automation.new_run(Trigger::Manual, None, now + HOUR);
        automation.skip_run(refused, now + 2 * HOUR);
        assert_eq!(
            automation.records[1],
            Entry::skipped(
                now + 2 * HOUR,
                SkipReason::UsageLimit {
                    agent: "claude".into()
                },
            )
        );
        let next = automation.new_run(Trigger::Manual, None, now + 3 * HOUR);
        assert!(
            automation
                .prompt(next, &zone, InterfaceLanguage::Japanese)
                .ends_with("[前回 · 2026-11-19 09:00 · 停止 · コンピュータが変わった]"),
            "{}",
            automation.prompt(next, &zone, InterfaceLanguage::Japanese)
        );
    }

    #[test]
    fn a_finished_run_counts_unseen_until_looked_at() {
        let now = at("2026-11-19T09:00");
        let mut automation = automation(daily("09:00"), now);
        let running = automation.new_run(Trigger::Scheduled, Some(now), now);
        assert_eq!(automation.unseen(), 0, "a run going is not unseen");
        automation.run_mut(running).unwrap().state = RunState::Succeeded;
        assert_eq!(automation.unseen(), 1);
        automation.run_mut(running).unwrap().seen = true;
        assert_eq!(automation.unseen(), 0);
    }

    #[test]
    fn an_own_folder_name_keeps_the_name_and_drops_what_no_system_takes() {
        assert_eq!(own_folder_name("이슈 정리", "a1b2c3"), "이슈-정리-a1b2c3");
        assert_eq!(own_folder_name("a/b:c?", "a1b2c3"), "abc-a1b2c3");
        assert_eq!(own_folder_name("  ", "a1b2c3"), "a1b2c3");
        assert_eq!(own_folder_name("..", "a1b2c3"), "a1b2c3");
    }

    /// Operator decision 2026-11-21: a run's last answer is in the section
    /// only while a window shows the run, the run screen's summary.
    #[test]
    fn a_runs_answer_rides_the_section_only_while_the_run_is_shown() {
        let now = at("2026-11-19T09:00");
        let mut automation = automation(daily("09:00"), now);
        let number = automation.new_run(Trigger::Manual, None, now);
        let run = automation.run_mut(number).unwrap();
        run.state = RunState::Succeeded;
        run.answer = answer_paragraph("보고서를 열었어요.");
        let stored = Stored {
            automations: vec![automation],
            ..Stored::default()
        };
        let answer = |shown: bool| {
            let section = AutomationsSnapshot::of(
                &stored,
                &seoul(),
                None,
                reads(&|id, run| shown && id == "abc123" && run == number),
            );
            match &section.items[0].records[0] {
                RecordSnapshot::Run(run) => run.answer.clone(),
                other => panic!("a run's record, not {other:?}"),
            }
        };
        assert_eq!(answer(false), None);
        assert_eq!(answer(true).as_deref(), Some("보고서를 열었어요."));
    }

    /// A result as a run keeps it: a file named `name` opened at `at`.
    fn result(name: &str, at: u64) -> RunResult {
        RunResult {
            display_id: format!("v-{name}-{at}"),
            at_unix_ms: at,
            kept: crate::view_layout::KeptView {
                kind: crate::view_layout::DisplayKind::File,
                label: name.into(),
                address: format!("/work/{name}"),
                committed: false,
                opener: None,
            },
        }
    }

    fn labels(automation: &Automation, number: u64) -> Vec<String> {
        automation
            .runs()
            .find(|run| run.number == number)
            .unwrap()
            .results
            .iter()
            .map(|result| result.kept.label.clone())
            .collect()
    }

    /// Operator choice 2026-11-24: a run keeps each View its agent opened
    /// once, the newest last: opening the same one again moves it to newest,
    /// and a repeat of the newest one changes nothing the book has to save.
    #[test]
    fn a_run_keeps_each_view_its_agent_opened_once_with_the_latest_open_newest() {
        let now = at("2026-11-19T09:00");
        let mut automation = automation(daily("09:00"), now);
        let number = automation.new_run(Trigger::Manual, None, now);
        assert!(automation.record_result(number, result("report.md", 1)));
        assert!(automation.record_result(number, result("chart.png", 2)));
        assert!(automation.record_result(number, result("report.md", 3)));
        assert_eq!(labels(&automation, number), ["chart.png", "report.md"]);
        assert!(
            !automation.record_result(number, result("report.md", 3)),
            "the newest again is no change"
        );
        assert!(
            !automation.record_result(number + 1, result("x.md", 4)),
            "a run that is not there keeps nothing"
        );
    }

    /// Engineering 15: the cap counts across the automation's runs and
    /// drops the oldest result, whichever run holds it; the newest and every
    /// other run's own stay.
    #[test]
    fn results_past_the_cap_drop_the_oldest_across_the_runs() {
        let now = at("2026-11-19T09:00");
        let mut automation = automation(daily("09:00"), now);
        let first = automation.new_run(Trigger::Manual, None, now);
        let second = automation.new_run(Trigger::Manual, None, now);
        // The older run holds half of the cap, then the newer run fills the
        // rest and one more.
        for index in 0..RESULT_CAP / 2 {
            assert!(automation.record_result(first, result(&format!("a{index}"), index as u64)));
        }
        for index in 0..=RESULT_CAP / 2 {
            let at = (RESULT_CAP / 2 + index) as u64;
            assert!(automation.record_result(second, result(&format!("b{index}"), at)));
        }
        let held = |number| labels(&automation, number).len();
        assert_eq!(held(first) + held(second), RESULT_CAP);
        assert_eq!(
            labels(&automation, first)[0],
            "a1",
            "the oldest, a0, went from the older run"
        );
        assert_eq!(
            labels(&automation, second).last().unwrap(),
            &format!("b{}", RESULT_CAP / 2),
            "the newest stays"
        );
    }

    /// Operator choice 2026-11-24: a run's results ride the section newest
    /// first, only while a window shows the run, as its answer does, and
    /// that it has some rides always; a book written before results read
    /// with none.
    #[test]
    fn a_runs_results_ride_the_section_newest_first_only_while_the_run_is_shown() {
        let now = at("2026-11-19T09:00");
        let mut automation = automation(daily("09:00"), now);
        let number = automation.new_run(Trigger::Manual, None, now);
        automation.record_result(number, result("report.md", 1));
        automation.record_result(number, result("chart.png", 2));
        let stored = Stored {
            automations: vec![automation],
            ..Stored::default()
        };
        let rows = |shown: bool| {
            let section = AutomationsSnapshot::of(
                &stored,
                &seoul(),
                None,
                reads(&|id, run| shown && id == "abc123" && run == number),
            );
            match &section.items[0].records[0] {
                RecordSnapshot::Run(run) => (run.results.clone(), run.has_results),
                other => panic!("a run's record, not {other:?}"),
            }
        };
        // Whether it has any is said either way: the 태스크 list reads it for every run.
        assert_eq!(rows(false), (Vec::new(), true));
        let (shown, has_results) = rows(true);
        assert!(has_results);
        assert_eq!(
            shown
                .iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>(),
            ["chart.png", "report.md"]
        );
        assert_ne!(shown[0].key, shown[1].key);
        let keys = stored.automations[0].runs().next().unwrap().results[1].key();
        assert_eq!(shown[0].key, keys, "a row's key names its result");

        // A book an earlier build wrote has no `results` on its runs.
        let mut book: serde_json::Value =
            serde_json::from_slice(&encode(&stored).unwrap()).unwrap();
        book["automations"][0]["records"][0]
            .as_object_mut()
            .unwrap()
            .remove("results")
            .expect("the run wrote its results");
        let read = decode(book.to_string().as_bytes()).unwrap();
        assert!(
            read.automations[0]
                .runs()
                .next()
                .unwrap()
                .results
                .is_empty()
        );
    }

    /// Engineering 15 on the read: a book written with a larger result cap
    /// reads cut to the newest results.
    #[test]
    fn a_book_with_more_results_than_the_cap_reads_cut_to_the_newest() {
        let now = at("2026-11-19T09:00");
        let mut automation = automation(daily("09:00"), now);
        let number = automation.new_run(Trigger::Manual, None, now);
        let run = automation.run_mut(number).unwrap();
        run.results = (0..RESULT_CAP + 5)
            .map(|index| result(&format!("f{index}"), index as u64))
            .collect();
        let stored = Stored {
            automations: vec![automation],
            ..Stored::default()
        };
        let read = decode(&encode(&stored).unwrap()).unwrap();
        let kept = labels(&read.automations[0], number);
        assert_eq!(kept.len(), RESULT_CAP);
        assert_eq!(kept[0], "f5");
    }

    fn once(date: &str, time: &str) -> Schedule {
        Schedule::Once {
            date: Day::parse(date).unwrap(),
            time: Clock::parse(time).unwrap(),
        }
    }

    /// mission-104 O-2, O-3: a once automation's time is handed over once
    /// and leaves no next time; a zone the machine moves to keeps a waiting
    /// one at its wall time there, even one that is past then, which runs
    /// as missed, and never gives a done one a time again.
    #[test]
    fn a_once_time_is_handed_over_once_and_a_zone_move_never_brings_a_done_one_back() {
        let zone = seoul();
        let made = at("2026-11-25T08:00");
        let mut automation = automation(once("2026-12-02", "09:00"), made);
        assert_eq!(automation.next_due_unix_ms, Some(at("2026-12-02T09:00")));
        assert!(!automation.done() && automation.waits());
        let due = automation
            .take_due(at("2026-12-02T09:00:01"), &zone, Notice::OnTick)
            .unwrap();
        assert_eq!(
            (due.due_unix_ms, due.missed),
            (at("2026-12-02T09:00"), None)
        );
        assert_eq!(automation.next_due_unix_ms, None);
        automation.new_run(Trigger::Scheduled, Some(due.due_unix_ms), due.due_unix_ms);
        assert!(!automation.done(), "its run goes");
        automation.records.clear();
        assert!(automation.done() && !automation.waits());

        // West of Seoul, 09:00 on that day is still to come: a done one
        // stays done.
        let new_york = TimeZone::get("America/New_York").unwrap();
        assert_eq!(
            automation.next_time(at("2026-12-02T09:30"), &new_york),
            None
        );

        // A waiting one keeps its wall time in the new zone, even past.
        let mut waiting = self::automation(once("2026-12-02", "09:00"), made);
        let utc = TimeZone::UTC;
        let moved = waiting.next_time(at("2026-12-02T20:00"), &utc).unwrap();
        assert_eq!(moved, once("2026-12-02", "09:00").once_at(&utc).unwrap());
        waiting.next_due_unix_ms = Some(moved);
        let late = waiting
            .take_due(moved + 3 * HOUR, &utc, Notice::OnTick)
            .unwrap();
        assert!(matches!(late.missed, Some(Entry::Missed { count: 1, .. })));
    }

    /// mission-104 O-7: a book with no once automation is written as an
    /// older build wrote it, so that build still reads it; one with a once
    /// automation names the kind an older build refuses.
    #[test]
    fn a_book_with_no_once_automation_writes_nothing_an_older_build_refuses() {
        let now = at("2026-11-19T09:00");
        let mut repeating = automation(daily("09:00"), now);
        let number = repeating.new_run(Trigger::Scheduled, Some(now), now);
        repeating.run_mut(number).unwrap().state = RunState::Succeeded;
        let book = Stored {
            automations: vec![repeating],
            ..Stored::default()
        };
        let written = String::from_utf8(encode(&book).unwrap()).unwrap();
        for new in ["look_run", "once", "done"] {
            assert!(!written.contains(new), "{new} in {written}");
        }
        let mut with_once = automation(once("2026-12-02", "09:00"), now);
        with_once.look_run = Some(1);
        let written = String::from_utf8(
            encode(&Stored {
                automations: vec![with_once.clone()],
                ..Stored::default()
            })
            .unwrap(),
        )
        .unwrap();
        assert!(written.contains(r#""kind": "once""#), "{written}");
        assert_eq!(decode(written.as_bytes()).unwrap().automations, [with_once]);
    }

    #[test]
    fn a_book_written_by_a_newer_build_is_refused_and_records_are_capped() {
        assert!(decode(br#"{"schema_version": 9}"#).is_err());
        let now = at("2026-11-19T09:00");
        let mut automation = automation(daily("09:00"), now);
        automation.records = (0..70)
            .map(|index| Entry::skipped(index, SkipReason::PreviousRunning))
            .collect();
        let stored = Stored {
            automations: vec![automation],
            ..Stored::default()
        };
        let read = decode(&encode(&stored).unwrap()).unwrap();
        assert_eq!(read.automations[0].records.len(), RECORD_CAP);
    }

    /// An agent automation is written field for field as before bot
    /// automations, so an older Hide reads the book it shares (PRD
    /// bot-automation D-29); a bot automation writes `bot` in place of
    /// `agent` and `folder`, and each reads back as it was.
    #[test]
    fn an_agent_automation_is_written_as_before_and_a_bot_s_in_its_place() {
        use serde_json::json;
        let now = at("2026-11-19T09:00");
        let agent = automation(daily("09:00"), now);
        let written = serde_json::to_value(&agent).unwrap();
        let keys: Vec<&str> = written
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "id",
                "name",
                "task",
                "schedule",
                "agent",
                "folder",
                "machine",
                "created_at_unix_ms",
                "next_due_unix_ms",
                "records",
                "next_run_number",
            ]
        );
        assert_eq!(written["agent"], json!({"kind": "claude"}));
        assert_eq!(
            written["folder"],
            json!({"path": "/home/me/hide/automations/x", "default": true, "worktree": false})
        );
        let mut bot = agent.clone();
        bot.runner = Runner::Bot(BotRun {
            id: "b1".into(),
            agent: None,
            project: None,
        });
        let written = serde_json::to_value(&bot).unwrap();
        assert_eq!(written["bot"], json!({"id": "b1"}));
        assert!(written.get("agent").is_none() && written.get("folder").is_none());
        for one in [agent, bot] {
            let read: Automation =
                serde_json::from_value(serde_json::to_value(&one).unwrap()).unwrap();
            assert_eq!(read, one);
        }
        let both = json!({
            "id": "a", "name": "n", "task": "t", "schedule": {"kind": "daily", "time": "09:00"},
            "agent": {"kind": "claude"}, "folder": {"path": "/p", "default": false, "worktree": false},
            "bot": {"id": "b1"}, "machine": "m", "created_at_unix_ms": 1, "records": [], "next_run_number": 0,
        });
        assert!(
            serde_json::from_value::<Automation>(both).is_err(),
            "one runner only"
        );
    }

    /// mission-164: the agent a bot automation's posts take is a
    /// definition file's id, read after this book and maybe gone by the
    /// next start. A book naming a kind this build lists no agent for
    /// reads whole and is written back naming it, where one such row used
    /// to fail the whole book; its time is refused where it posts
    /// (`checked_bot`).
    #[test]
    fn a_book_naming_a_kind_no_agent_is_listed_for_reads_and_writes_back_as_written() {
        let now = at("2026-11-19T09:00");
        let kept = automation(daily("09:00"), now);
        let mut theirs = kept.clone();
        theirs.id = "theirs".into();
        theirs.runner = Runner::Bot(BotRun {
            id: "b1".into(),
            agent: Some(crate::model::DeskSelection {
                agent: Some(hide_desk::AdapterId::CLAUDE),
                model: Some("m".into()),
                effort: None,
                profile: None,
            }),
            project: None,
        });
        let book = Stored {
            automations: vec![kept.clone(), theirs],
            ..Stored::default()
        };
        let mut value: serde_json::Value = serde_json::from_slice(&encode(&book).unwrap()).unwrap();
        value["automations"][1]["bot"]["agent"]["agent"] = "opencode".into();

        let read = decode(&serde_json::to_vec(&value).unwrap()).expect("the book reads");
        assert_eq!(read.automations[0], kept);
        let opencode = hide_desk::AdapterId::named("opencode").expect("a well-formed kind");
        assert!(!opencode.listed());
        let Runner::Bot(run) = &read.automations[1].runner else {
            panic!("the bot automation stays one");
        };
        assert_eq!(
            run.agent.as_ref().and_then(|pick| pick.agent),
            Some(opencode)
        );
        let written: serde_json::Value = serde_json::from_slice(&encode(&read).unwrap()).unwrap();
        assert_eq!(
            written["automations"][1]["bot"]["agent"],
            serde_json::json!({"agent": "opencode", "model": "m", "effort": null})
        );
    }

    /// The write side fits the read side: a book at every cap, each text
    /// at its longest in the character JSON spells widest (a control
    /// character, six bytes), is under the size a read refuses, so a book
    /// this core wrote always reads back. Measured one automation and one
    /// close at a time and added up, which only overcounts.
    #[test]
    fn a_book_at_every_cap_reads_back() {
        let wide = |count: usize| "\u{1}".repeat(count);
        let now = at("2026-11-19T09:00");
        let mut full = automation(daily("09:00"), now);
        full.name = "\u{1d11e}".repeat(NAME_CAP);
        full.task = wide(TASK_CAP);
        full.machine = "m".repeat(64);
        full.runner = Runner::Agent {
            agent: AgentChoice {
                kind: "antigravity".into(),
                profile: Some("p".repeat(128)),
                model: Some("m".repeat(128)),
                effort: Some("e".repeat(128)),
            },
            folder: Folder {
                path: wide(1024),
                default: true,
                worktree: false,
            },
        };
        full.paused = Some(Pause {
            reason: PauseReason::MachineChanged,
            at_unix_ms: u64::MAX,
        });
        let branch = full.run_branch(u64::MAX);
        // A start as the runtime makes it, each text at its longest: a
        // first prompt is the task with the last run's line and answer.
        let ask = |brief: Option<String>| Ask {
            command: Some(crate::coordination::Command::Spawn {
                pick: None,
                mission: None,
                plan_node: None,
                plan: None,
                parent: None,
                machine: None,
                name: format!("auto-{}-r{}-a{}", "i".repeat(16), u64::MAX, u32::MAX),
                intent: attempt_intent(&"i".repeat(16), u64::MAX, u32::MAX),
                kind: "antigravity".into(),
                repo: Some(wide(1024)),
                branch: Some(branch.clone()),
                path: None,
                args: vec!["--session".into(), "c".repeat(256)],
                launch: hide_agent_adapter::LaunchChoice {
                    model: Some("m".repeat(128)),
                    effort: Some("e".repeat(128)),
                },
                brief,
                task: Some(crate::coordination::SpawnTask {
                    kind: crate::coordination::TaskKind::Automation,
                    target: Some("i".repeat(16)),
                }),
                beside: false,
                profile: Some("p".repeat(128)),
            }),
            worktree: Some(branch.clone()),
        };
        for index in 0..RECORD_CAP {
            let number = full.new_run(Trigger::Missed, Some(u64::MAX), u64::MAX);
            let run = full.run_mut(number).unwrap();
            // One run goes at a time; it holds its attempt's start.
            run.state = if index == 0 {
                RunState::Starting
            } else {
                RunState::Stopped
            };
            run.ask = (index == 0).then(|| ask(Some(wide(TASK_CAP + 64 + ANSWER_CAP))));
            run.ended_at_unix_ms = Some(u64::MAX);
            run.reason = Some(reason_code(&wide(1000)));
            run.agent_id = Some("a".repeat(128));
            run.conversation = Some(Conversation {
                kind: "antigravity".into(),
                id: "c".repeat(256),
            });
            run.answer = answer_paragraph(&wide(5000));
            run.branch = Some(branch.clone());
            // One opening of an automation starts at a time.
            run.opened = Some(Opened {
                number: u32::MAX,
                agent_id: Some("a".repeat(128)),
                ask: (index == 1).then(|| ask(None)),
            });
            run.opens = u32::MAX;
        }
        // The results the cap keeps, each at its longest, spread over the
        // runs (the cap counts across them, so any spread adds up alike).
        for index in 0..RESULT_CAP {
            let run = full
                .records
                .iter_mut()
                .filter_map(|entry| match entry {
                    Entry::Run(run) => Some(run),
                    _ => None,
                })
                .nth(index % RECORD_CAP)
                .unwrap();
            run.results.push(RunResult {
                display_id: wide(64),
                at_unix_ms: u64::MAX,
                kept: crate::view_layout::KeptView {
                    kind: crate::view_layout::DisplayKind::Diff,
                    label: wide(crate::view_layout::KEPT_LABEL_LIMIT),
                    address: wide(RESULT_ADDRESS_LIMIT),
                    committed: true,
                    opener: None,
                },
            });
        }
        let choice = full.agent_run().expect("an agent automation").0.clone();
        let one = |automations: Vec<Automation>, cleanups: Vec<Cleanup>| {
            encode(&Stored {
                schema_version: SCHEMA_VERSION,
                automations,
                last_choice: Some(choice.clone()),
                cleanups,
                unreadable: Some(Unreadable {
                    file: wide(255),
                    at_unix_ms: u64::MAX,
                }),
            })
            .unwrap()
            .len() as u64
        };
        let cleanup = Cleanup {
            automation: full.id.clone(),
            run: u64::MAX,
            machine: "m".repeat(64),
            intents: (1..=MAX_ATTEMPTS)
                .map(|attempt| attempt_intent(&full.id, u64::MAX, attempt))
                .chain([open_intent(&full.id, u64::MAX, u32::MAX)])
                .collect(),
            worktree: Some(RunWorktree {
                repo: wide(1024),
                branch: branch.clone(),
            }),
            tries: u32::MAX,
            next_at_unix_ms: u64::MAX,
            generation: u64::MAX,
        };
        let total = one(vec![full], Vec::new()) * AUTOMATION_CAP as u64
            + one(Vec::new(), vec![cleanup]) * CLEANUP_CAP as u64;
        assert!(total < READ_CAP, "{total} bytes at the caps");
    }
}

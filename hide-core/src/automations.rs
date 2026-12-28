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
#[cfg(test)]
use schemars::JsonSchema;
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
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "AutomationAgent"))]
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
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "AutomationFolder"))]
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
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "AutomationBot"))]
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
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "AutomationPauseReason"))]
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
    /// The operator deleted the thread it wakes (round-3 decision 7): quiet,
    /// since they did it, and turning it on again makes a new thread
    /// (decision 22).
    ThreadDeleted,
    /// Its runs could not check what they look at three times in a row
    /// ([`UNCHECKED_STOP`], round-3 `놓치지 않기`).
    Unchecked,
}

impl PauseReason {
    /// Whether the automation stopped itself for a person to fix: its own
    /// Needs You line (D-12).
    pub fn asks(self) -> bool {
        !matches!(self, Self::Operator | Self::ThreadDeleted)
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
            Self::ThreadDeleted => "automation_thread_deleted",
            Self::Unchecked => "automation_unchecked",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "AutomationPause"))]
pub struct Pause {
    pub reason: PauseReason,
    pub at_unix_ms: u64,
}

/// What started a run (B19, B20).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "AutomationTrigger"))]
pub enum Trigger {
    Scheduled,
    Manual,
    Missed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "AutomationRunState"))]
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
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "AutomationSpend"))]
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
    /// What a bot run's agent reported (round-3 decision 4), and its line;
    /// none while it works and for a run that never reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// The thread a bot run woke, and the bot whose room holds it. A run from
/// before one thread per automation (round-3) opened its own thread; one
/// since wakes the automation's thread with a message of its own, `item`,
/// whose reply ends the run.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunPost {
    pub number: u64,
    pub bot: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<u64>,
}

/// The bot's reply that holds an automation's card (round-3 decision 13):
/// its thread and item, and which of the reply's drafts the operator
/// registered (`DraftCard`), none for one the bot made at once.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "AutomationOrigin"))]
pub struct Origin {
    pub thread: u64,
    pub item: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<u32>,
}

/// A bot automation's draft its bot put on a reply (round-3 카드, `hide
/// automation draft`): every line of the card, `schedule` none while
/// 언제 is the blank the operator fills. The book holds nothing of it until
/// the operator registers it, with one `add` naming it (`Draft::card`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "AutomationDraftCard"))]
pub struct DraftCard {
    pub name: String,
    pub task: String,
    /// The bot the automation writes to and what its posts take.
    pub bot: BotRun,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
    #[serde(default, skip_serializing_if = "Notify::is_found")]
    pub notify: Notify,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Until>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<Method>,
}

/// The drafts one reply carries at most.
pub const REPLY_DRAFTS: usize = 4;

/// Where what a bot automation's run found goes (round-3 decision 6): the
/// three values the book keeps. What a task says about when ("남아 있으면
/// 매일") is the task's words, not a fourth value.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "AutomationNotify"))]
pub enum Notify {
    /// 볼 게 있을 때만: the main bot says a run that found something, at
    /// the bottom of its conversation; a quiet run says nothing.
    #[default]
    Found,
    /// 모아만 두기: every run stays in its thread; only a question the
    /// thread puts to the operator reaches them.
    Collect,
    /// 불러 주기: each run calls the operator in 내 차례, the desktop
    /// notice and the phone, with `했어` and `30분 뒤에 다시`.
    Call,
}

impl Notify {
    fn is_found(&self) -> bool {
        *self == Self::Found
    }

    /// Whether the main bot says a run that ended with `outcome` (round-3
    /// `볼 게 있을 때만 메인 봇이 말한다`), the one answer for when it
    /// speaks: a run that found something or ended the automation, and the
    /// last run before the day it runs until, while it notifies
    /// `Found`. A collecting one says nothing, and a call is its own notice.
    pub fn speaks(self, outcome: Outcome, last: bool) -> bool {
        self == Self::Found && (matches!(outcome, Outcome::Found | Outcome::Done) || last)
    }
}

/// When a bot automation ends by itself (round-3 `언제까지`); none runs it
/// until the operator turns it off.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "AutomationUntil"))]
pub enum Until {
    /// Through this day on the machine's wall clock: the last time on or
    /// before it is its last run.
    Date(Day),
    /// Until a run reports `done`: the condition, as the bot wrote it for
    /// the card's 끝 line and for every run's agent.
    Done(String),
}

/// How a bot automation's runs check what they look at, as the operator
/// reads it (the card's 확인 line, and its steps under 자세히), including
/// what counts as not able to check. Its first run settles it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "AutomationMethod"))]
pub struct Method {
    pub line: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<String>,
    /// When a run counts as not able to check (`--method-miss`, the card's
    /// 못 봄 rule under its steps); written only where given (round-3
    /// decision 18).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub miss: Option<String>,
}

/// How one run of a bot automation ended, as its agent reported it with
/// `hide automation report` (round-3 decision 4); a run that reported
/// nothing counts as `Found` (decision 11).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "AutomationOutcome"))]
pub enum Outcome {
    /// 볼 것 있음.
    Found,
    /// 없음: the run folds into its thread and reaches nothing else.
    Nothing,
    /// 못 봄: it could not check (a sign-in page, an address that did not
    /// open); three in a row stop the automation.
    Unchecked,
    /// 다 됨: the condition of [`Until::Done`] holds, so the automation ends.
    Done,
}

/// A run's mark on its message in the automation's thread (round-3): the
/// run, and how it ended as its agent reported it; none of `outcome` once
/// a reply follows the message is a run that ended without reporting, which
/// counts as found (decision 11). What the thread folds a quiet run by.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "AutomationRunMark"))]
pub struct RunMark {
    pub number: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A run's report: when, what, and its one line ("게시판 열림 · 미답변 3개"),
/// and the time the run went for, which runs of one bot that went for the
/// same time return together by (round-3 decision 9); none for a run made
/// by hand.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub at_unix_ms: u64,
    pub outcome: Outcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_unix_ms: Option<u64>,
}

/// What a bot automation's runs reported so far, kept on the automation
/// since a quiet run keeps no record (round-3 decision 12): the last
/// report (the card's 마지막 확인), the quiet runs since one last found
/// something, when that was, the runs in a row that could not check, and
/// whether its main bot was told it found nothing for long (round-3 `정리
/// 묻기`), which a found run clears.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "AutomationOutcomes"))]
pub struct Outcomes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<Report>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub quiet: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found_at_unix_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unchecked: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quiet_told: bool,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

impl Outcomes {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Runs in a row that could not check before the automation stops for a
/// person (round-3 `놓치지 않기`).
pub const UNCHECKED_STOP: u32 = 3;
/// A bot automation has found nothing for long (round-3 `정리 묻기`) once
/// this many quiet runs in a row came and this long passed since one last
/// found something (or since it was made): its main bot then asks the
/// operator whether to run it less often, turn it off or leave it.
pub const QUIET_ASK_RUNS: u32 = 10;
pub const QUIET_ASK_MS: u64 = 14 * 24 * 60 * 60 * 1000;
/// The longest line a report, a check or a check's step keeps, in
/// characters.
pub const NOTE_CAP: usize = 200;
/// Steps a check keeps.
pub const METHOD_STEPS_CAP: usize = 8;
/// The longest `done` condition, in characters.
pub const UNTIL_CAP: usize = 200;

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
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "AutomationSkipReason"))]
pub enum SkipReason {
    /// The automation's run was still going (D-14).
    PreviousRunning,
    /// The agent's account read 100% before its reset (D-16).
    UsageLimit { agent: String },
    /// Hide Bot was off in Settings › Bots, so a bot automation's time
    /// wrote no post (PRD bot-automation D-17); it runs again by itself once
    /// Hide Bot is on.
    BotOff,
    /// Its bot's threads held every seat its cap allows for longer than a
    /// run waits for one (round-3 decisions 8, 17): the run's message was
    /// taken back from the seat line.
    SeatsFull,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "AutomationMissedReason"))]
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

    pub(crate) fn run(&self) -> Option<&Run> {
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
    /// A bot automation's own: what stage 3 of the bot's automations keeps
    /// (round-3), each written only for an automation that uses it, so a
    /// book with none of them reads in every earlier build (decision 18).
    pub bot_run: BotRunState,
}

/// What a bot automation keeps across its runs (round-3): the thread they
/// wake, where its thread starts in the bot's conversation, where a run's
/// finding goes, when it ends by itself, how it checks, what its runs
/// reported, and when it ended or calls again. Empty for an agent
/// automation and for a bot automation from before stage 3 until its next
/// run.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BotRunState {
    /// The thread every run wakes (decision 2): its own, made by its first
    /// run, or the thread of the work a bot's follow-up continues.
    pub thread: Option<u64>,
    /// The bot's reply that holds its card (decision 13): its own thread
    /// starts from it when that reply is in the bot's conversation. None
    /// for one made from a window or a pane with no card, whose thread
    /// starts in no message.
    pub origin: Option<Origin>,
    pub notify: Notify,
    pub until: Option<Until>,
    pub method: Option<Method>,
    pub outcomes: Outcomes,
    /// It ended by itself: its date passed or a run reported `done`.
    pub ended_at_unix_ms: Option<u64>,
    /// A call asked again later (`30분 뒤에 다시`): one run then, whatever
    /// its schedule.
    pub again_at_unix_ms: Option<u64>,
    /// When its wait last woke its thread, and how the wait ended then
    /// (`Schedule::Wait`): the card's `마지막으로 깨운 때`, the run's
    /// handover line, and the start of a repeating wait's rest.
    pub woke: Option<Woke>,
}

/// When a bot automation's wait woke its thread, how the wait ended, and
/// for a pull request's CI the head whose checks ended, which a repeating
/// one passes over when it waits again.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "AutomationWoke"))]
pub struct Woke {
    pub at_unix_ms: u64,
    #[serde(flatten)]
    pub outcome: crate::waits::WaitOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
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
    #[serde(default)]
    thread: Option<u64>,
    #[serde(default)]
    origin: Option<Origin>,
    #[serde(default)]
    notify: Notify,
    #[serde(default)]
    until: Option<Until>,
    #[serde(default)]
    method: Option<Method>,
    #[serde(default)]
    outcomes: Outcomes,
    #[serde(default)]
    ended_at_unix_ms: Option<u64>,
    #[serde(default)]
    again_at_unix_ms: Option<u64>,
    #[serde(default)]
    woke: Option<Woke>,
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
            bot_run: BotRunState {
                thread: stored.thread,
                origin: stored.origin,
                notify: stored.notify,
                until: stored.until,
                method: stored.method,
                outcomes: stored.outcomes,
                ended_at_unix_ms: stored.ended_at_unix_ms,
                again_at_unix_ms: stored.again_at_unix_ms,
                woke: stored.woke,
            },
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
    #[serde(skip_serializing_if = "Option::is_none")]
    thread: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin: Option<&'a Origin>,
    #[serde(skip_serializing_if = "Notify::is_found")]
    notify: Notify,
    #[serde(skip_serializing_if = "Option::is_none")]
    until: Option<&'a Until>,
    #[serde(skip_serializing_if = "Option::is_none")]
    method: Option<&'a Method>,
    #[serde(skip_serializing_if = "Outcomes::is_empty")]
    outcomes: &'a Outcomes,
    #[serde(skip_serializing_if = "Option::is_none")]
    ended_at_unix_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    again_at_unix_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    woke: Option<&'a Woke>,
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
            thread: self.bot_run.thread,
            origin: self.bot_run.origin.as_ref(),
            notify: self.bot_run.notify,
            until: self.bot_run.until.as_ref(),
            method: self.bot_run.method.as_ref(),
            outcomes: &self.bot_run.outcomes,
            ended_at_unix_ms: self.bot_run.ended_at_unix_ms,
            again_at_unix_ms: self.bot_run.again_at_unix_ms,
            woke: self.bot_run.woke.as_ref(),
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

    /// The thread the run going now is in: the one its message went to,
    /// whatever its automation writes to since, else the one it is about to
    /// wake.
    pub fn running_thread(&self) -> Option<u64> {
        let run = self.active_run()?;
        let post = run.thread.as_ref();
        post.map(|post| post.number).or(self.bot_run.thread)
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
    /// A bot automation that ended by itself (round-3 `언제까지`), like a
    /// done once automation, is done too: neither runs on schedule again.
    pub fn done(&self) -> bool {
        if self.bot_run.ended_at_unix_ms.is_some() {
            return self.on();
        }
        self.schedule.is_once()
            && self.on()
            && self.next_due_unix_ms.is_none()
            && self.bot_run.again_at_unix_ms.is_none()
            && !self
                .active_run()
                .is_some_and(|run| run.trigger != Trigger::Manual)
    }

    /// Whether it still has a time to come or a run to finish: what keeps
    /// the daemon from its idle exit (D-19). A done once automation with no
    /// run going has neither, nor has one that ended by itself.
    pub fn waits(&self) -> bool {
        let ended = self.bot_run.ended_at_unix_ms.is_some();
        (self.on()
            && !ended
            && (self.next_due_unix_ms.is_some()
                || self.bot_run.again_at_unix_ms.is_some()
                || !self.schedule.is_once()))
            || self.active_run().is_some()
    }

    /// Its next time after the clock or the zone moved: a repeating
    /// schedule's next one from `now`; a once automation's one time in
    /// `zone` while it waits, even one now past, which then runs as missed,
    /// and none once its time was taken, so a done one never runs again.
    /// None past the day it runs until, and none once it ended.
    pub fn next_time(&self, now: u64, zone: &TimeZone) -> Option<u64> {
        if self.bot_run.ended_at_unix_ms.is_some() {
            return None;
        }
        if self.schedule.is_once() {
            return self
                .next_due_unix_ms
                .and_then(|_| self.schedule.once_at(zone));
        }
        self.within_until(self.schedule.next_after(now, zone), zone)
    }

    /// Its next time from `now` by its schedule, within the day it runs
    /// until: what a make, an edit and a turn on again set.
    pub fn next_due_from(&self, now: u64, zone: &TimeZone) -> Option<u64> {
        if self.bot_run.ended_at_unix_ms.is_some() {
            return None;
        }
        self.within_until(self.schedule.next_after(now, zone), zone)
    }

    /// `due`, unless it falls after the day the automation runs until.
    fn within_until(&self, due: Option<u64>, zone: &TimeZone) -> Option<u64> {
        let Some(Until::Date(day)) = &self.bot_run.until else {
            return due;
        };
        due.filter(|due| local_date(*due, zone).is_some_and(|date| date <= day.date()))
    }

    /// Whether the run that goes now is its last: it runs until a day, no
    /// time is left on or before it, and it has not ended already (a run
    /// made by hand after its end ends nothing).
    pub fn last_run(&self) -> bool {
        matches!(self.bot_run.until, Some(Until::Date(_)))
            && self.schedule.wait().is_none()
            && self.bot_run.ended_at_unix_ms.is_none()
            && self.next_due_unix_ms.is_none()
            && self.bot_run.again_at_unix_ms.is_none()
    }

    /// Whether its wait is one to wait on again after its last wake: a
    /// repeating wait that woke for a CI end or a check command's exit 0. A
    /// pull request merged or closed, which ends its CI for good, ends it.
    pub fn waits_again(&self) -> bool {
        use crate::waits::WaitOutcome;
        self.schedule.wait().is_some_and(|(_, repeat)| repeat)
            && self.bot_run.woke.as_ref().is_none_or(|woke| {
                matches!(
                    woke.outcome,
                    WaitOutcome::CiPassed
                        | WaitOutcome::CiFailed { .. }
                        | WaitOutcome::RunSucceeded
                )
            })
    }

    /// Whether a wait automation runs until a day now past on `zone`'s wall
    /// clock: it ends then, since no time of its own says it was the last.
    pub fn wait_past_until(&self, now: u64, zone: &TimeZone) -> bool {
        let Some(Until::Date(day)) = &self.bot_run.until else {
            return false;
        };
        self.schedule.wait().is_some()
            && self.bot_run.ended_at_unix_ms.is_none()
            && local_date(now, zone).is_some_and(|today| today > day.date())
    }

    /// Ends it by itself (round-3 `언제까지`): no time is left, and it is
    /// done until a person edits its end or its schedule.
    pub fn end(&mut self, at_unix_ms: u64) {
        self.bot_run.ended_at_unix_ms = Some(at_unix_ms);
        self.next_due_unix_ms = None;
        self.bot_run.again_at_unix_ms = None;
    }

    /// Whether a quiet run ending at `now` makes it one that found nothing
    /// for long (`QUIET_ASK_RUNS`, `QUIET_ASK_MS`, round-3 `정리 묻기`) whose
    /// main bot was not told yet: one that notifies `found`, is on, has not
    /// ended and is not running its last time. Read by `conclude` before it
    /// counts the run.
    fn quiet_for_long(&self, now: u64) -> bool {
        let tally = &self.bot_run.outcomes;
        self.bot_run.notify.is_found()
            && self.on()
            && self.bot_run.ended_at_unix_ms.is_none()
            && !self.last_run()
            && !tally.quiet_told
            && tally.quiet.saturating_add(1) >= QUIET_ASK_RUNS
            && now.saturating_sub(self.quiet_since()) >= QUIET_ASK_MS
    }

    /// Whether its main bot is told now that it found nothing for long: its
    /// last run was quiet, the told mark stands and it has not ended. What
    /// Hide's line on the returned result reads.
    pub fn quiet_told(&self) -> bool {
        self.bot_run.outcomes.quiet_told
            && !self.done()
            && self
                .bot_run
                .outcomes
                .last
                .as_ref()
                .is_some_and(|last| last.outcome == Outcome::Nothing)
    }

    /// Since when its quiet runs found nothing: when one last found
    /// something, else when it was made.
    pub fn quiet_since(&self) -> u64 {
        self.bot_run
            .outcomes
            .found_at_unix_ms
            .unwrap_or(self.created_at_unix_ms)
    }

    /// What finished bot run `number` leaves the automation, by what its
    /// agent reported (round-3 decisions 4, 11, 12), the one place a
    /// report is read: a run that reported nothing counts as found; a quiet
    /// one keeps no record and is counted, with when one last found
    /// something; three in a row that could not check stop it for a person;
    /// `done`, and the last run before the day it runs until, end it.
    /// Whether this quiet run is the one its main bot is told of, as it found
    /// nothing for long (`quiet_for_long`): once in a quiet stretch, marked
    /// until a run finds something.
    pub fn conclude(&mut self, number: u64, now: u64) -> bool {
        let Some(run) = self.run_mut(number) else {
            return false;
        };
        let outcome = run.outcome.unwrap_or(Outcome::Found);
        let note = run.note.clone();
        let manual = run.trigger == Trigger::Manual;
        let due_unix_ms = (!manual).then_some(run.due_unix_ms).flatten();
        // A wait that wakes once has had its one wake once that run ended; a
        // run made by hand leaves it waiting.
        let tells = outcome == Outcome::Nothing && self.quiet_for_long(now);
        let woken_once = !manual && self.schedule.wait().is_some() && !self.waits_again();
        let last = self.last_run() || woken_once;
        let tally = &mut self.bot_run.outcomes;
        tally.last = Some(Report {
            at_unix_ms: now,
            outcome,
            note,
            due_unix_ms,
        });
        match outcome {
            Outcome::Found => {
                tally.quiet = 0;
                tally.found_at_unix_ms = Some(now);
                tally.unchecked = 0;
                tally.quiet_told = false;
            }
            Outcome::Nothing => {
                tally.quiet = tally.quiet.saturating_add(1);
                tally.unchecked = 0;
                tally.quiet_told |= tells;
                let look = self.look_run;
                self.records.retain(|entry| {
                    !matches!(entry, Entry::Run(run) if run.number == number)
                        || entry.held()
                        || look == Some(number)
                });
            }
            Outcome::Unchecked => {
                tally.unchecked = tally.unchecked.saturating_add(1);
                if tally.unchecked >= UNCHECKED_STOP && self.on() {
                    self.stop_for_person(PauseReason::Unchecked, now);
                }
            }
            Outcome::Done => {
                tally.unchecked = 0;
                self.end(now);
            }
        }
        if last && self.bot_run.ended_at_unix_ms.is_none() {
            self.end(now);
        }
        tells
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
            self.within_until(self.schedule.next_after(now, zone), zone)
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
            outcome: None,
            note: None,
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

    /// Bot run `number`, whose message waited for a seat at its bot's cap
    /// too long and was taken back, becomes a skipped time (round-3
    /// decisions 8, 17), joining the line of times skipped so before it.
    pub fn seats_full(&mut self, number: u64, at_unix_ms: u64) {
        let before = self.records.len();
        self.records
            .retain(|entry| !matches!(entry, Entry::Run(run) if run.number == number));
        if self.records.len() != before {
            self.skip(at_unix_ms, SkipReason::SeatsFull);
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

/// The day `unix_ms` falls on in `zone`.
fn local_date(unix_ms: u64, zone: &TimeZone) -> Option<jiff::civil::Date> {
    let at = jiff::Timestamp::from_millisecond(i64::try_from(unix_ms).ok()?).ok()?;
    Some(at.to_zoned(zone.clone()).date())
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

/// The reports a run's handover names: the newest first, at most this
/// many (round-3 decision 3), so a handover does not grow with its runs.
const HANDOVER_REPORTS: usize = 3;

/// What a bot automation's run hands its thread's new conversation in place
/// of its visible words (round-3 decision 3, PRD bot-automation D-19): the
/// task, then Hide's lines naming the automation, the run and the project
/// it chose, how it checks, when it ends, what its last runs reported, and
/// the rules every agent of every run gets alike: nobody watches, so what
/// the operator decides goes to a question card, and the run ends by
/// reporting how it went with `hide automation report`. The thread's own
/// conversation before reaches the new session as its handover; these lines
/// are what Hide keeps of the runs. In `language`, the operator's, since
/// they join the operator's task.
pub fn bot_prompt(
    automation: &Automation,
    run: u64,
    project: Option<&crate::model::DeskMention>,
    zone: &TimeZone,
    language: InterfaceLanguage,
) -> String {
    let words = handover_words(language);
    let name = &automation.name;
    let project = project
        .map(|chip| format!(" · @project({} {})", chip.id, chip.name))
        .unwrap_or_default();
    let mut lines = vec![(words.head)(name, run) + &project + "]"];
    let state = &automation.bot_run;
    // A run its wait woke is told what the wait saw: `#4139 merged`.
    if let (Some((target, _)), Some(woke)) = (automation.schedule.wait(), &state.woke)
        && automation
            .runs()
            .any(|woken| woken.number == run && woken.trigger != Trigger::Manual)
    {
        lines.push(format!("{}: {}", words.woke, woke.outcome.sentence(target)));
    }
    if let Some(method) = &state.method {
        lines.push(format!("{}: {}", words.method, method.line));
        lines.extend(method.steps.iter().map(|step| format!("- {step}")));
        if let Some(miss) = &method.miss {
            lines.push(format!("{}: {miss}", words.miss));
        }
    }
    match &state.until {
        Some(Until::Done(condition)) => lines.push(format!("{}: {condition}", words.until_done)),
        Some(Until::Date(day)) if automation.last_run() => {
            lines.push(format!("{}: {}", words.last_run, day_text(*day)));
        }
        Some(Until::Date(day)) => lines.push(format!("{}: {}", words.until_date, day_text(*day))),
        None => {}
    }
    let reports: Vec<String> = automation
        .runs()
        .rev()
        .filter(|earlier| earlier.number < run)
        .filter_map(|earlier| {
            // A run that ended without a report counts as found (decision 11).
            let outcome = earlier
                .outcome
                .or((earlier.state == RunState::Succeeded).then_some(Outcome::Found))?;
            let at = local_minute(earlier.ended_at_unix_ms?, zone);
            let note = earlier.note.as_deref().unwrap_or_default();
            Some(
                format!("- {at} · {} {note}", outcome_word(outcome))
                    .trim_end()
                    .to_owned(),
            )
        })
        .take(HANDOVER_REPORTS)
        .collect();
    if !reports.is_empty() {
        lines.push(format!("{}:", words.reports));
        lines.extend(reports);
    }
    if state.outcomes.quiet > 0 {
        lines.push((words.quiet)(state.outcomes.quiet));
    }
    lines.push(format!(
        "{} {}",
        words.rule,
        (words.report)(matches!(state.until, Some(Until::Done(_))))
    ));
    format!("{}\n\n{}", automation.task, lines.join("\n"))
}

/// `2026-12-31`.
fn day_text(day: Day) -> String {
    let date = day.date();
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

/// The outcome as the command names it, which the handover quotes back.
fn outcome_word(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Found => "found",
        Outcome::Nothing => "nothing",
        Outcome::Unchecked => "unchecked",
        Outcome::Done => "done",
    }
}

/// Hide's words of a run's handover, in one language.
struct HandoverWords {
    head: fn(&str, u64) -> String,
    woke: &'static str,
    method: &'static str,
    /// The line before a method's miss rule (`--method-miss`).
    miss: &'static str,
    until_done: &'static str,
    until_date: &'static str,
    last_run: &'static str,
    reports: &'static str,
    quiet: fn(u32) -> String,
    rule: &'static str,
    /// How the run ends, `done` named only where its until is a condition
    /// (`Until::Done`): elsewhere the core refuses it
    /// (`automation_report_not_until_done`), and an agent shown it reads
    /// it as "this run is over".
    report: fn(bool) -> &'static str,
}

fn handover_words(language: InterfaceLanguage) -> HandoverWords {
    match language {
        InterfaceLanguage::English => HandoverWords {
            head: |name, run| format!("[Automation \"{name}\" · run {run}"),
            woke: "It woke because",
            method: "How it checks",
            miss: "It counts as unchecked when",
            until_done: "It ends when",
            until_date: "It runs through",
            last_run: "This is its last run; say that it ends today",
            reports: "Last runs",
            quiet: |count| format!("Quiet runs since one last found something: {count}"),
            rule: "An automation woke this thread at its time and nobody is watching: do not wait for a person, and ask what the operator has to decide with a question card (`hide thread ask`).",
            report: |done| {
                if done {
                    "End the run with `hide automation report found|nothing|unchecked|done --note \"<one line>\"`: found when there is something the operator should see, nothing when there is not, unchecked when you could not check (a sign-in page, an address that did not open), done only when its end condition above holds, never because this run is over. A run that reports nothing counts as found."
                } else {
                    "End the run with `hide automation report found|nothing|unchecked --note \"<one line>\"`: found when there is something the operator should see, nothing when there is not, unchecked when you could not check (a sign-in page, an address that did not open). A run that reports nothing counts as found."
                }
            },
        },
        InterfaceLanguage::Korean => HandoverWords {
            head: |name, run| format!("[자동화 \"{name}\" · {run}번째 회차"),
            woke: "깨운 까닭",
            method: "확인 방법",
            miss: "못 봄(unchecked)으로 남길 때",
            until_done: "끝나는 때",
            until_date: "이날까지",
            last_run: "이번이 마지막 회차예요. 오늘로 끝난다고 말해 주세요",
            reports: "지난 회차",
            quiet: |count| format!("마지막으로 찾은 뒤 조용히 끝난 회차: {count}번"),
            rule: "정해 둔 시간에 자동화가 이 스레드를 깨웠고 지켜보는 사람이 없어요. 사람을 기다리지 말고, 운영자가 정해야 할 것은 확인 카드(`hide thread ask`)로 물어보세요.",
            report: |done| {
                if done {
                    "회차는 `hide automation report found|nothing|unchecked|done --note \"<한 줄>\"`로 끝내세요: 운영자가 볼 것이 있으면 found, 없으면 nothing, 확인하지 못했으면(로그인 화면, 열리지 않는 주소) unchecked, 위의 끝나는 때가 되었을 때만 done(이번 회차가 끝났다고 done이 아니에요). 알리지 않은 회차는 found로 쳐요."
                } else {
                    "회차는 `hide automation report found|nothing|unchecked --note \"<한 줄>\"`로 끝내세요: 운영자가 볼 것이 있으면 found, 없으면 nothing, 확인하지 못했으면(로그인 화면, 열리지 않는 주소) unchecked. 알리지 않은 회차는 found로 쳐요."
                }
            },
        },
        InterfaceLanguage::Japanese => HandoverWords {
            head: |name, run| format!("[自動化「{name}」· {run}回目"),
            woke: "起こした理由",
            method: "確認のしかた",
            miss: "確認できなかった(unchecked)とするとき",
            until_done: "終わるとき",
            until_date: "この日まで",
            last_run: "今回が最後の回です。今日で終わると伝えてください",
            reports: "前の回",
            quiet: |count| format!("最後に見つけてから静かに終わった回: {count}回"),
            rule: "決めた時刻に自動化がこのスレッドを起こしました。見ている人はいません。人を待たず、オペレーターが決めることは確認カード(`hide thread ask`)で聞いてください。",
            report: |done| {
                if done {
                    "回は `hide automation report found|nothing|unchecked|done --note \"<一行>\"` で終えてください: オペレーターが見るものがあれば found、なければ nothing、確認できなければ(ログイン画面、開かないアドレス) unchecked、上の終わるときを満たしたときだけ done(この回が終わったからではありません)。報告しなかった回は found として扱います。"
                } else {
                    "回は `hide automation report found|nothing|unchecked --note \"<一行>\"` で終えてください: オペレーターが見るものがあれば found、なければ nothing、確認できなければ(ログイン画面、開かないアドレス) unchecked。報告しなかった回は found として扱います。"
                }
            },
        },
        InterfaceLanguage::SimplifiedChinese => HandoverWords {
            head: |name, run| format!("[自动化“{name}”· 第 {run} 次运行"),
            woke: "唤醒原因",
            method: "检查方式",
            miss: "记为无法检查(unchecked)的情况",
            until_done: "结束条件",
            until_date: "运行到这一天",
            last_run: "这是最后一次运行,请说明今天结束",
            reports: "前几次运行",
            quiet: |count| format!("上次发现以来安静结束的次数:{count}"),
            rule: "自动化在设定时间唤醒了这个话题,没有人在看:不要等人,需要操作者决定的事用确认卡片(`hide thread ask`)来问。",
            report: |done| {
                if done {
                    "用 `hide automation report found|nothing|unchecked|done --note \"<一行>\"` 结束本次运行:有操作者该看的内容用 found,没有用 nothing,无法检查(登录页面、打不开的地址)用 unchecked,只有满足上面的结束条件时用 done(不是因为本次运行结束了)。没有报告的运行按 found 处理。"
                } else {
                    "用 `hide automation report found|nothing|unchecked --note \"<一行>\"` 结束本次运行:有操作者该看的内容用 found,没有用 nothing,无法检查(登录页面、打不开的地址)用 unchecked。没有报告的运行按 found 处理。"
                }
            },
        },
    }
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
    /// Its name and task; a registration that names its draft card
    /// (`card`) may leave them out, and the card's own are taken (the
    /// phone sends only what the operator picked).
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub task: String,
    /// Its schedule; none only for a draft (`draft`), whose 언제 the
    /// operator fills when they register it.
    #[serde(default)]
    pub schedule: Option<Asked>,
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
    /// A bot automation's notify, end and check (round-3); an agent
    /// automation takes none of them. Left out, a draft card's own are
    /// taken, else the defaults (`found`, until it is turned off); `until:
    /// null` is until it is turned off over the card's end, and `method:
    /// null` no check method over the card's.
    #[serde(default)]
    pub notify: Option<Notify>,
    #[serde(default, with = "double_option")]
    pub until: Option<Option<Until>>,
    #[serde(default, with = "double_option")]
    pub method: Option<Option<Method>>,
    /// Put it on the reply under way as a draft card instead of making it
    /// (`hide automation draft`, round-3 카드): only a bot's seat does.
    #[serde(default)]
    pub draft: bool,
    /// The draft card the operator registers with this call (`Origin`
    /// with its draft): its thread is where the automation starts from, and
    /// the same card registered again answers the automation it made.
    #[serde(default)]
    pub card: Option<Origin>,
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
    #[serde(default)]
    pub notify: Option<Notify>,
    /// `Some(None)` runs it until it is turned off (계속).
    #[serde(default, with = "double_option")]
    pub until: Option<Option<Until>>,
    #[serde(default, with = "double_option")]
    pub method: Option<Option<Method>>,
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
    /// A bot automation's run tells how it ended (round-3 decision 4): the
    /// run going in the thread of the caller's seat. Only an agent in a
    /// bot's thread makes it.
    Report {
        outcome: Outcome,
        #[serde(default)]
        note: Option<String>,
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
    /// `hide automation mark-read` (with-hide/hide#4407): a once automation's
    /// run that succeeded leaves Unread as when a window looked at it, and
    /// the automation and its records stay.
    MarkRead {
        id: String,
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
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "AutomationsUnreadable"))]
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
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "AutomationsSection"))]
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
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "Automation"))]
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
    /// A bot automation's thread, its state now and the question a run of
    /// this automation puts to the operator there, which the bot's
    /// conversation shows at its bottom (round-3); none before its first run
    /// made it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<AutomationThread>,
    /// The bot's reply that holds its card, and the draft there it was
    /// registered from: where the card is drawn as this automation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    #[serde(skip_serializing_if = "Notify::is_found")]
    pub notify: Notify,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<Until>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<Method>,
    #[serde(skip_serializing_if = "Outcomes::is_empty")]
    pub outcomes: Outcomes,
    /// It ended by itself (its date passed, or a run reported `done`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at_unix_ms: Option<u64>,
    /// A call asked again later runs then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub again_at_unix_ms: Option<u64>,
    /// When its wait last woke its thread, and how the wait ended.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub woke: Option<Woke>,
}

/// The thread a bot automation wakes, as the snapshot names it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct AutomationThread {
    pub number: u64,
    pub bot: String,
    pub state: Option<crate::model::DeskThreadState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ask: Option<AutomationQuestion>,
}

/// The question an automation's run puts to the operator in its thread now,
/// whole, as its card holds it: the bottom of the bot's conversation shows it
/// where 내 차례 shows its line, and an answer from either place answers
/// the thread's one question (round-3 `놓치지 않기`). Hide places it as it
/// stands; nothing rewrites it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct AutomationQuestion {
    /// The question's own id (`desk:<thread>:<item>`), which `×` folds and
    /// an answer in words quotes; none for Hide's own question for using the
    /// screen, which only its two choices answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The card's item, which an answer from its buttons names; none for a
    /// reply Hide AI read as a question, which any reply answers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<u64>,
    pub question: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    pub at_ms: u64,
    /// The automation's own call (불러 주기): its two answers are Hide's,
    /// which wake no agent.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub call: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "AutomationRecentSpend"))]
pub struct RecentSpend {
    #[serde(flatten)]
    pub spend: Spend,
    pub runs: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "AutomationRecord"))]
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
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "AutomationRun"))]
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A bot automation's run's thread as its mark reads it: its state now,
/// none once the thread is gone (the cap took it, or its bot was deleted),
/// and the bot whose room it is in.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "AutomationRunThread"))]
pub struct RunThread {
    pub number: u64,
    pub bot: String,
    pub state: Option<crate::model::DeskThreadState>,
    /// The run's own message in the thread, where a press on the run opens
    /// it (round-3, automation and thread both ways); none for a run before
    /// one thread per automation, whose thread is its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<u64>,
}

/// One row of a run's 결과: the View's kind and name, and the `key` a press
/// on it names it by (`RunResult::key`).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "AutomationRunResult"))]
pub struct ResultSnapshot {
    pub key: String,
    pub kind: crate::view_layout::DisplayKind,
    pub label: String,
}

/// A thread's bot, and the question one of its automations' runs puts there.
pub type BotQuestion = (String, Option<AutomationQuestion>);

/// What the section reads of the runtime besides the book.
pub struct SectionReads<'a> {
    pub run_pane: &'a dyn Fn(&Run) -> Option<String>,
    pub opened_pane: &'a dyn Fn(&Opened) -> Option<String>,
    pub shown: &'a dyn Fn(&str, u64) -> bool,
    pub bot_agent: &'a dyn Fn(&BotRun) -> AgentChoice,
    /// A registered project's folder by the id the book keeps.
    pub project_folder: &'a dyn Fn(&str) -> Option<String>,
    pub thread_state: &'a dyn Fn(u64) -> Option<crate::model::DeskThreadState>,
    /// A thread's bot and the question a run of an automation, by its id,
    /// puts to the operator there now; none for a thread that is gone.
    pub thread_ask: &'a dyn Fn(u64, &str) -> Option<BotQuestion>,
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
            thread_ask,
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
                                item: post.item,
                            }),
                            outcome: run.outcome,
                            note: run.note.clone(),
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
                thread: automation.bot_run.thread.and_then(|number| {
                    let (bot, ask) = thread_ask(number, &automation.id)?;
                    Some(AutomationThread {
                        number,
                        bot,
                        state: thread_state(number),
                        ask,
                    })
                }),
                origin: automation.bot_run.origin,
                notify: automation.bot_run.notify,
                until: automation.bot_run.until.clone(),
                method: automation.bot_run.method.clone(),
                outcomes: automation.bot_run.outcomes.clone(),
                ended_at_unix_ms: automation.bot_run.ended_at_unix_ms,
                again_at_unix_ms: automation.bot_run.again_at_unix_ms,
                woke: automation.bot_run.woke.clone(),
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

/// One line of words: trimmed, at most `cap` characters, no control
/// character; `code` refuses any other, and an empty one.
fn checked_line(text: &str, cap: usize, code: &'static str) -> Result<String, &'static str> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > cap || text.chars().any(char::is_control) {
        return Err(code);
    }
    Ok(text.to_owned())
}

/// A run's report line (`hide automation report --note`).
pub fn checked_note(note: Option<&str>) -> Result<Option<String>, &'static str> {
    note.map(|note| checked_line(note, NOTE_CAP, "automation_note_invalid"))
        .transpose()
}

/// A check method as the bot wrote it: its line, at most
/// [`METHOD_STEPS_CAP`] steps and its miss rule, each one line.
pub fn checked_method(method: &Method) -> Result<Method, &'static str> {
    const INVALID: &str = "automation_method_invalid";
    if method.steps.len() > METHOD_STEPS_CAP {
        return Err(INVALID);
    }
    Ok(Method {
        line: checked_line(&method.line, NOTE_CAP, INVALID)?,
        steps: method
            .steps
            .iter()
            .map(|step| checked_line(step, NOTE_CAP, INVALID))
            .collect::<Result<_, _>>()?,
        miss: method
            .miss
            .as_deref()
            .map(|miss| checked_line(miss, NOTE_CAP, INVALID))
            .transpose()?,
    })
}

/// An end as asked: a day not before today in `zone`, or a condition of
/// one line.
pub fn checked_until(until: &Until, now: u64, zone: &TimeZone) -> Result<Until, &'static str> {
    match until {
        Until::Date(day) => {
            if local_date(now, zone).is_some_and(|today| day.date() < today) {
                return Err("automation_until_past");
            }
            Ok(Until::Date(*day))
        }
        Until::Done(condition) => Ok(Until::Done(checked_line(
            condition,
            UNTIL_CAP,
            "automation_until_invalid",
        )?)),
    }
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
        kind,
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
            thread_ask: &|_, _| None,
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
            bot_run: BotRunState::default(),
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

    /// A bot automation of stage 3 (round-3): its finding goes to the main
    /// bot by default, it runs until it is turned off, and its thread is
    /// made by its first run.
    fn bot_automation(now: u64) -> Automation {
        Automation {
            runner: Runner::Bot(BotRun {
                id: "b1".into(),
                agent: None,
                project: None,
            }),
            ..automation(daily("09:00"), now)
        }
    }

    /// Round-3 decision 18: what stage 3 keeps of a bot automation is
    /// written only where it is used, so an automation that uses none of it
    /// is written in the shape every earlier build reads, and each value
    /// reads back as it was written.
    #[test]
    fn a_bot_automation_writes_its_thread_notify_end_and_reports_only_where_set() {
        let now = at("2026-12-18T21:40");
        let plain = bot_automation(now);
        let written = serde_json::to_value(&plain).unwrap();
        for key in [
            "thread",
            "origin",
            "notify",
            "until",
            "method",
            "outcomes",
            "ended_at_unix_ms",
            "again_at_unix_ms",
            "woke",
        ] {
            assert!(written.get(key).is_none(), "{key} written unset");
        }
        let mut set = plain.clone();
        set.bot_run = BotRunState {
            thread: Some(170),
            origin: Some(Origin {
                thread: hide_kit::layout::DESK_CONVERSATION_BASE,
                item: 41,
                draft: Some(0),
            }),
            notify: Notify::Collect,
            until: Some(Until::Date(Day::parse("2026-12-31").unwrap())),
            method: Some(Method {
                line: "질문 게시판의 미답변을 봐요".into(),
                steps: vec!["게시판의 미답변 탭을 열어요".into()],
                miss: Some("로그인 화면이 나오면 못 봄으로 남겨요".into()),
            }),
            outcomes: Outcomes {
                last: Some(Report {
                    at_unix_ms: now,
                    outcome: Outcome::Nothing,
                    note: Some("미답변 0개".into()),
                    due_unix_ms: None,
                }),
                quiet: 2,
                found_at_unix_ms: Some(now - 24 * HOUR),
                unchecked: 0,
                quiet_told: false,
            },
            ended_at_unix_ms: None,
            again_at_unix_ms: Some(now + HOUR),
            woke: Some(Woke {
                at_unix_ms: now,
                outcome: crate::waits::WaitOutcome::CiPassed,
                head: Some("b2".into()),
            }),
        };
        let written = serde_json::to_value(&set).unwrap();
        assert_eq!(
            written["woke"],
            serde_json::json!({"at_unix_ms": now, "outcome": "ci_passed", "head": "b2"})
        );
        assert_eq!(written["notify"], "collect");
        assert_eq!(written["until"], serde_json::json!({"date": "2026-12-31"}));
        assert_eq!(
            written["method"]["miss"],
            "로그인 화면이 나오면 못 봄으로 남겨요"
        );
        assert_eq!(written["outcomes"]["quiet"], 2);
        assert!(written["outcomes"].get("unchecked").is_none());
        let read: Automation = serde_json::from_value(written).unwrap();
        assert_eq!(read, set);
        let done: Until =
            serde_json::from_value(serde_json::json!({"done": "#4139가 머지되면"})).unwrap();
        assert_eq!(done, Until::Done("#4139가 머지되면".into()));
    }

    /// mission-169: a repeating wait waits again after a CI end or a check
    /// command's exit 0, and a merge or a close ends a repeating CI wait for
    /// good; a wait that wakes once never waits again once it woke.
    #[test]
    fn a_wait_waits_again_only_when_it_repeats_and_its_target_can_end_again() {
        use crate::waits::{WaitOutcome, WaitTarget};
        let made = at("2026-12-18T21:40");
        let mut ci = bot_automation(made);
        ci.schedule = Schedule::Wait {
            target: WaitTarget::Ci(12),
            repeat: true,
        };
        let woke = |outcome| {
            Some(Woke {
                at_unix_ms: made,
                outcome,
                head: None,
            })
        };
        assert!(ci.waits_again(), "before its first wake");
        ci.bot_run.woke = woke(WaitOutcome::CiFailed { checks: Vec::new() });
        assert!(ci.waits_again());
        ci.bot_run.woke = woke(WaitOutcome::Merged);
        assert!(!ci.waits_again(), "a merged pull request has no more CI");
        let mut once = bot_automation(made);
        once.schedule = Schedule::Wait {
            target: WaitTarget::Pr(12),
            repeat: false,
        };
        assert!(!once.waits_again());
    }

    /// Scenario run, grok and agy: a run is shown `done` only where its
    /// automation ends on a condition, the one place the core takes it, so
    /// an agent does not read it as "this run is over".
    #[test]
    fn a_runs_handover_names_done_only_where_it_ends_on_a_condition() {
        let now = at("2026-12-19T09:00");
        let mut automation = bot_automation(now);
        for language in [InterfaceLanguage::English, InterfaceLanguage::Korean] {
            let text = bot_prompt(&automation, 1, None, &TimeZone::UTC, language);
            assert!(
                text.contains("hide automation report found|nothing|unchecked --note")
                    && !text.contains("|done"),
                "{text}"
            );
        }
        // In the interface language: Korean words, never English ones.
        let korean = bot_prompt(
            &automation,
            1,
            None,
            &TimeZone::UTC,
            InterfaceLanguage::Korean,
        );
        assert!(
            korean.contains("1번째 회차")
                && korean.contains("회차는 `hide automation report")
                && !korean.contains("End the run"),
            "{korean}"
        );
        // A day's end is no condition either.
        automation.bot_run.until = Some(Until::Date(Day::parse("2026-12-31").unwrap()));
        let text = bot_prompt(
            &automation,
            1,
            None,
            &TimeZone::UTC,
            InterfaceLanguage::Korean,
        );
        assert!(
            text.contains("이날까지: 2026-12-31") && !text.contains("|done"),
            "{text}"
        );
        // The run is handed the method's miss rule, so it knows when to report unchecked.
        automation.bot_run.method = Some(Method {
            line: "Reads the board".into(),
            steps: vec!["Open the unanswered tab".into()],
            miss: Some("A sign-in page counts as not checked".into()),
        });
        let text = bot_prompt(
            &automation,
            1,
            None,
            &TimeZone::UTC,
            InterfaceLanguage::English,
        );
        assert!(
            text.contains("How it checks: Reads the board\n- Open the unanswered tab\nIt counts as unchecked when: A sign-in page counts as not checked"),
            "{text}"
        );
        assert_eq!(
            checked_method(&Method {
                line: "a".into(),
                steps: vec![],
                miss: Some("x".repeat(NOTE_CAP + 1))
            }),
            Err("automation_method_invalid")
        );
        automation.bot_run.until = Some(Until::Done("#4139 is merged".into()));
        let text = bot_prompt(
            &automation,
            1,
            None,
            &TimeZone::UTC,
            InterfaceLanguage::English,
        );
        assert!(
            text.contains("It ends when: #4139 is merged")
                && text.contains("hide automation report found|nothing|unchecked|done --note"),
            "{text}"
        );
    }

    /// Round-3 decisions 4, 11, 12: a run that reported nothing counts as
    /// found; a quiet run keeps no record and is counted until one finds
    /// something; three in a row that could not check stop the automation
    /// for a person; `done` ends it.
    #[test]
    fn a_runs_report_counts_quiet_runs_stops_after_three_unchecked_and_ends_on_done() {
        let now = at("2026-12-19T09:00");
        let mut automation = bot_automation(now);
        let run = |automation: &mut Automation, outcome: Option<Outcome>, at: u64| {
            let number = automation.new_run(Trigger::Scheduled, Some(at), at);
            let run = automation.run_mut(number).unwrap();
            run.state = RunState::Succeeded;
            run.outcome = outcome;
            automation.conclude(number, at);
            number
        };
        let found = run(&mut automation, None, now);
        assert_eq!(automation.bot_run.outcomes.found_at_unix_ms, Some(now));
        assert_eq!(
            automation
                .bot_run
                .outcomes
                .last
                .as_ref()
                .map(|report| report.outcome),
            Some(Outcome::Found)
        );
        let quiet = run(&mut automation, Some(Outcome::Nothing), now + 24 * HOUR);
        run(&mut automation, Some(Outcome::Nothing), now + 48 * HOUR);
        assert_eq!(automation.bot_run.outcomes.quiet, 2);
        assert!(
            automation.run_mut(quiet).is_none(),
            "a quiet run keeps no record"
        );
        assert!(automation.run_mut(found).is_some());
        for day in 3..5 {
            run(
                &mut automation,
                Some(Outcome::Unchecked),
                now + day * 24 * HOUR,
            );
            assert!(automation.on());
        }
        run(
            &mut automation,
            Some(Outcome::Unchecked),
            now + 5 * 24 * HOUR,
        );
        assert_eq!(automation.bot_run.outcomes.unchecked, UNCHECKED_STOP);
        assert_eq!(
            automation.paused.map(|pause| pause.reason),
            Some(PauseReason::Unchecked)
        );
        assert!(PauseReason::Unchecked.asks());
        assert!(
            !PauseReason::ThreadDeleted.asks(),
            "the operator's own delete rings nothing"
        );
        let mut until = bot_automation(now);
        until.bot_run.until = Some(Until::Done("#4139가 머지되면".into()));
        run(&mut until, Some(Outcome::Done), now);
        assert!(until.done() && !until.waits());
        assert_eq!(until.next_time(now + HOUR, &seoul()), None);
    }

    /// Round-3 `정리 묻기`: the quiet run that ends after an automation
    /// found nothing for two weeks over ten quiet runs is the one its main
    /// bot is told of, decided when the run ends, once in a quiet stretch; a
    /// run that could not check counts neither way, a found run starts the
    /// stretch again, and one that collects or ends never asks.
    #[test]
    fn only_the_quiet_run_that_ends_past_two_weeks_and_ten_runs_asks_and_once() {
        const DAY: u64 = 24 * HOUR;
        let made = at("2026-12-01T09:00");
        // Whether the run, ending at `at`, is told.
        let run = |automation: &mut Automation, outcome: Outcome, at: u64| {
            let number = automation.new_run(Trigger::Scheduled, Some(at), at);
            let run = automation.run_mut(number).unwrap();
            run.state = RunState::Succeeded;
            run.outcome = Some(outcome);
            automation.conclude(number, at)
        };
        let mut automation = bot_automation(made);
        // Twelve quiet runs in a day: many runs, but not long.
        for hour in 0..12 {
            assert!(!run(&mut automation, Outcome::Nothing, made + hour * HOUR));
        }
        // A daily run's turn: found on day 0 at 09:00:20, the day-14 run ends
        // at 09:00:25, five seconds past two weeks, and is the one told.
        let found = made + 20_000;
        assert!(!run(&mut automation, Outcome::Found, found));
        let asked: Vec<u64> = (1..=20)
            .filter(|day| run(&mut automation, Outcome::Nothing, made + day * DAY + 25_000))
            .collect();
        assert_eq!(asked, [14]);
        assert!(automation.quiet_told());
        // A found run starts the stretch again; a run that could not check on
        // the day the stretch turns long does not use up the ask.
        let found = made + 21 * DAY;
        assert!(!run(&mut automation, Outcome::Found, found));
        assert!(!automation.quiet_told());
        let asked: Vec<u64> = (1..=20)
            .filter(|day| {
                let outcome = if *day == 14 {
                    Outcome::Unchecked
                } else {
                    Outcome::Nothing
                };
                run(&mut automation, outcome, found + day * DAY)
            })
            .collect();
        assert_eq!(asked, [15]);
        // One that collects, and one whose last run this is, never ask.
        let mut collect = bot_automation(made);
        collect.bot_run.notify = Notify::Collect;
        collect.bot_run.outcomes.quiet = QUIET_ASK_RUNS;
        assert!(!run(&mut collect, Outcome::Nothing, made + 30 * DAY));
        let mut ending = bot_automation(made);
        ending.bot_run.until = Some(Until::Date(Day::parse("2026-12-31").unwrap()));
        ending.next_due_unix_ms = None;
        ending.bot_run.outcomes.quiet = QUIET_ASK_RUNS;
        assert!(ending.last_run());
        assert!(!run(&mut ending, Outcome::Nothing, made + 30 * DAY));
        assert!(!ending.quiet_told());
    }

    /// Round-3 `언제까지`: no time after the day it runs until; the last run
    /// before it ends the automation and is said.
    #[test]
    fn a_bot_automation_runs_through_its_day_and_its_last_run_ends_it() {
        let zone = seoul();
        let now = at("2026-12-30T10:00");
        let mut automation = bot_automation(now);
        automation.bot_run.until = Some(Until::Date(Day::parse("2026-12-31").unwrap()));
        automation.next_due_unix_ms = automation.next_due_from(now, &zone);
        assert_eq!(automation.next_due_unix_ms, Some(at("2026-12-31T09:00")));
        let due = automation
            .take_due(at("2026-12-31T09:00"), &zone, Notice::OnTick)
            .unwrap();
        assert_eq!(automation.next_due_unix_ms, None, "nothing after 12-31");
        assert!(automation.last_run());
        assert!(
            Notify::Found.speaks(Outcome::Nothing, true),
            "the last run is said"
        );
        let number = automation.new_run(Trigger::Scheduled, Some(due.due_unix_ms), due.due_unix_ms);
        automation.run_mut(number).unwrap().state = RunState::Succeeded;
        automation.run_mut(number).unwrap().outcome = Some(Outcome::Nothing);
        automation.conclude(number, at("2026-12-31T09:05"));
        assert!(automation.done());
        assert!(
            checked_until(&Until::Date(Day::parse("2026-12-29").unwrap()), now, &zone).is_err(),
            "a day past"
        );
    }

    /// Round-3 decision 6 and `볼 게 있을 때만 메인 봇이 말한다`: the main
    /// bot says a run that found something or ended it, only while it
    /// notifies `found`.
    #[test]
    fn the_main_bot_speaks_only_for_a_found_or_ending_run_of_a_found_notify() {
        assert!(Notify::Found.speaks(Outcome::Found, false));
        assert!(Notify::Found.speaks(Outcome::Done, false));
        assert!(!Notify::Found.speaks(Outcome::Nothing, false));
        assert!(!Notify::Found.speaks(Outcome::Unchecked, false));
        for notify in [Notify::Collect, Notify::Call] {
            for outcome in [Outcome::Found, Outcome::Done, Outcome::Nothing] {
                assert!(!notify.speaks(outcome, true), "{notify:?} {outcome:?}");
            }
        }
    }

    /// Round-3 decision 18: the section carries a bot automation's thread,
    /// its question and its reports only where they are set, so an older
    /// phone or Mac reads the rest as before.
    #[test]
    fn the_section_names_a_bot_automation_s_thread_question_and_reports_only_where_set() {
        let now = at("2026-12-23T09:01");
        let mut plain = Stored::default();
        plain.automations.push(bot_automation(now));
        let item = serde_json::to_value(
            &AutomationsSnapshot::of(&plain, &seoul(), None, reads(&|_, _| false)).items[0],
        )
        .unwrap();
        for key in ["thread", "notify", "until", "method", "outcomes"] {
            assert!(item.get(key).is_none(), "{key}");
        }
        let mut book = plain.clone();
        book.automations[0].bot_run.thread = Some(170);
        let ask = AutomationQuestion {
            id: Some("desk:170:9".into()),
            item: Some(9),
            question: "인프런 로그인이 풀려서 오늘은 못 봤어요".into(),
            choices: vec!["다시 로그인했어".into()],
            at_ms: now,
            call: false,
        };
        let asked = ask.clone();
        let thread_ask = move |thread: u64, _: &str| {
            (thread == 170).then(|| ("b1".to_owned(), Some(asked.clone())))
        };
        let section = AutomationsSnapshot::of(
            &book,
            &seoul(),
            None,
            SectionReads {
                thread_ask: &thread_ask,
                thread_state: &|_| Some(crate::model::DeskThreadState::Asking),
                ..reads(&|_, _| false)
            },
        );
        let thread = section.items[0].thread.as_ref().unwrap();
        assert_eq!((thread.number, thread.bot.as_str()), (170, "b1"));
        assert_eq!(thread.ask.as_ref(), Some(&ask));
        let item = serde_json::to_value(&section.items[0]).unwrap();
        assert_eq!(item["thread"]["ask"]["item"], 9);
        assert_eq!(item["thread"]["ask"]["id"], "desk:170:9");
        assert!(item["thread"]["ask"].get("call").is_none());
    }
}

//! What a phone sees of Hide Bot (PRD Hide Bot 2 B35-B37, D-32, D-38): the
//! core's `desk` and `desk_threads` sections, trimmed to the bot tab's tiles,
//! a room's thread rows and the bots' 내 차례 lines. It carries no file path,
//! no attachment, no project, no Memory, no always-added words and no session
//! a thread started; the bots are listed only while Settings › Bots has Hide
//! Bot is on, so the phone draws its bot tab only then (B35). Only the
//! structs below reach the wire, so a field the core adds to a bot or a row
//! stays on the Mac until it is named here.
//!
//! What a thread's state, mark, unread dot and ask are is the core's; the
//! phone draws the values with the desktop's own rules (`web/src/deskThreads.ts`,
//! `web/src/ownAsks.ts`).

use serde::Serialize;

use super::bot_thread::pathless;
use super::{LIST_BUDGET, wire_len};
use crate::agent_state::RowMark;
use crate::agent_state::work::family::SessionPull;
use crate::model::{
    DeskAgentSnapshot, DeskBotLook, DeskBotSnapshot, DeskBotThreads, DeskCheck, DeskCheckKind,
    DeskLimit, DeskOutputKind, DeskOutsidePlace, DeskRunningWork, DeskSelection, DeskSnapshot,
    DeskThreadAsk, DeskThreadAskKind, DeskThreadBlocked, DeskThreadCounts, DeskThreadMade,
    DeskThreadPreview, DeskThreadRow, DeskThreadState, DeskThreadsSection,
};
use hide_desk::AdapterId;

/// The most of a frame the bots' conversations' rows take: a quarter, so the
/// threads' rows keep the rest.
const CONVERSATION_BUDGET: usize = LIST_BUDGET / 4;

/// The bytes every bot's `확인할 것` may take whole, the oldest first; one
/// past them is sent with its first line and no choices, says so (`cut`) and
/// is answered in its thread. Past twice as many bytes the newest are left
/// out and counted (`checks_more`) until older ones are answered, so no
/// number of questions makes a frame the relay refuses.
const CHECKS_BUDGET: usize = LIST_BUDGET / 4;

/// The longest reply line a row carries, in characters: one line on a
/// phone's row.
const LINE_CHARS: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PhoneBots {
    /// This Mac's bots in the desktop's order, the default bot first; none
    /// while Hide Bot is off (B35).
    pub bots: Vec<PhoneBot>,
    /// The agents a bot's box picks from, each with its models, efforts and
    /// profiles and why one cannot be picked: the desktop snapshot's own
    /// list (`desk.agents`), so the phone's box draws the desktop's agent
    /// bar (operator 2026-12-07, mission-135). An addition sent always,
    /// empty while no agent is switched on, so a phone tells that box, which
    /// asks for an agent, from a Mac before it, which sends none and whose
    /// bar only names the bot's. Only the catalog's own agents: a page
    /// shipped before [`Self::added_agents`] looks each row's kind up among
    /// the kinds it was built with as it draws a room's bar, and stops at
    /// one it does not have (1.4.3, `providerLabel`).
    pub agents: Vec<DeskAgentSnapshot>,
    /// The agents a definition file adds to those (`[acp]`), which follow
    /// them in a box's list. An addition under a key of its own, so a page
    /// before it passes them by and offers the catalog's agents alone; the
    /// name of one such agent on a bot, a thread or a reply it draws as
    /// written, as it draws any kind it has no mark for.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub added_agents: Vec<DeskAgentSnapshot>,
    /// The threads the core's section lists, its newest and the live ones
    /// older than them, oldest first; a room loads a bot's older ones by
    /// `list`.
    pub rows: Vec<PhoneThreadRow>,
    /// Rows past the frame's budget, the oldest first, which no frame carries.
    #[serde(skip_serializing_if = "is_zero")]
    pub omitted: usize,
    /// The threads that ask the operator (B37), oldest first, as the
    /// desktop lists them: the words of each line the notice list stands in
    /// 내 차례.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub asks: Vec<PhoneBotAsk>,
    /// The questions the operator read and left (`desk_threads.resting`):
    /// the words of each line the notice list rests in the 에이전트 tab's 쉬는
    /// 중, as the desktop's 태스크 list rests them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub resting: Vec<PhoneBotAsk>,
    /// The thread folder holds an index this build cannot read: nothing can
    /// be posted or read.
    #[serde(skip_serializing_if = "is_false")]
    pub unreadable: bool,
    /// The bots of the devices this computer opens, which the box's `@` lists
    /// after its own (`DeskSnapshot::device_bots`, PRD bot-other-device);
    /// absent while none and from a computer before them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub device_bots: Vec<crate::model::DeskDeviceBot>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneBot {
    pub id: String,
    /// Moves when any of this bot's rows moves, including those outside the frame.
    pub rows_rev: u64,
    pub name: String,
    /// The default bot, Hide, which wears Hide's icon.
    pub default: bool,
    /// Its face, the animal and colour; none for the default bot.
    pub look: Option<DeskBotLook>,
    /// The agent, model and effort its next post goes on (B8), each model
    /// and effort as the agent's own list names it.
    pub agent: Option<AdapterId>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// What its room's box has picked for the next post, by id: the
    /// desktop's `bots[].selection`, which a post goes on and which the
    /// phone's agent bar draws and changes (mission-135), the first agent
    /// switched on while the bot has no pick (`desk_box_selection`). With
    /// none here a post is refused (`no_agent`), so the box asks for one.
    pub selection: DeskSelection,
    /// A thread of it holds a reply no window has read (B2).
    pub unread: bool,
    /// A thread of it stands in 내 차례 (B2's orange dot).
    pub turn: bool,
    pub counts: DeskThreadCounts,
    /// It has threads older than `rows`, which `list` with its id reads.
    pub more: bool,
    /// Its source conversations by number (mission-156): the room's top
    /// line opens each by its number, its row there or not, since a row the
    /// budget dropped is read by no `list` (review S12); absent while none
    /// and from a Mac before them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<u64>,
    pub conversation: Option<PhoneConversation>,
    /// How many threads were started in Hide with it
    /// (`DeskBotThreads::listed`). A phone asks `threads` (the one that
    /// moved last first, or those a word finds) only of a bot that has it.
    pub listed: u32,
    /// Where its talk from outside came from (`DeskBotThreads::outside`, bot
    /// contract B17); a phone before it reads past it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub outside: Vec<DeskOutsidePlace>,
    /// Places left out of `outside`.
    pub outside_more: u32,
    /// What waits on the operator over its main box, the oldest first
    /// (`DeskBotThreads::checks`). Sent empty too, so a phone tells it from
    /// a computer before it, whose list the phone makes of what it is sent.
    pub checks: Vec<PhoneCheck>,
    /// Checks left out of `checks` past [`CHECKS_BUDGET`], the newest: the
    /// phone counts them and says they are on the computer.
    #[serde(skip_serializing_if = "is_zero")]
    pub checks_more: usize,
    /// The first sentence of its words, which the box's `@` lists beside its
    /// name (`DeskBotSnapshot::role`, PRD bot-to-bot-talk 3); absent for
    /// empty words and from a Mac before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

/// A [`DeskCheck`] as the phone is sent it: its words without a path, and
/// the pane of a session left on the Mac.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneCheck {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_thread: Option<u64>,
    pub title: String,
    pub since_unix_ms: u64,
    pub what: PhoneCheckKind,
    pub folds: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub automation: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asker: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_bot: Option<crate::model::DeskDeviceBot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lost: Option<crate::model::DeskLostWork>,
}

/// [`DeskCheckKind`] with the phone's words.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PhoneCheckKind {
    Question {
        question: String,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        choices: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        item: Option<u64>,
        writes: bool,
        #[serde(skip_serializing_if = "is_false")]
        more: bool,
        /// Only its first line, and none of its choices, are here
        /// ([`CHECKS_BUDGET`]): its thread holds it whole.
        #[serde(skip_serializing_if = "is_false")]
        cut: bool,
    },
    Approval {
        card: crate::model::DeskCardKind,
    },
    Session {
        name: String,
        line: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        subject: Option<crate::model::AskSubject>,
        #[serde(skip_serializing_if = "Option::is_none")]
        asks: Option<crate::model::DeskAskKind>,
    },
    Mission {
        mission: String,
        title: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        line: Option<String>,
    },
    Blocked {
        line: String,
    },
    Stopped {
        #[serde(skip_serializing_if = "Option::is_none")]
        limit: Option<DeskLimit>,
    },
    AutomationStopped {
        id: String,
        reason: crate::automations::PauseReason,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
}

/// `limit` as a phone reads it: the agent's own line may name a path.
pub(super) fn phone_limit(limit: DeskLimit) -> DeskLimit {
    DeskLimit {
        said: limit.said.as_deref().map(pathless),
        ..limit
    }
}

impl PhoneCheck {
    fn of(check: &DeskCheck) -> Self {
        let what = match &check.what {
            DeskCheckKind::Question {
                question,
                choices,
                item,
                writes,
                more,
            } => PhoneCheckKind::Question {
                question: pathless(question),
                choices: choices.clone(),
                item: *item,
                writes: *writes,
                more: *more,
                cut: false,
            },
            DeskCheckKind::Approval { card } => PhoneCheckKind::Approval { card: *card },
            DeskCheckKind::Session {
                name,
                line,
                subject,
                asks,
                ..
            } => PhoneCheckKind::Session {
                name: name.clone(),
                line: cut(line),
                subject: subject.clone(),
                asks: *asks,
            },
            DeskCheckKind::Mission {
                mission,
                title,
                line,
            } => PhoneCheckKind::Mission {
                mission: mission.clone(),
                title: cut(title),
                line: line.as_deref().map(cut),
            },
            DeskCheckKind::Blocked { line } => PhoneCheckKind::Blocked { line: cut(line) },
            DeskCheckKind::Stopped { limit } => PhoneCheckKind::Stopped {
                limit: limit.clone().map(phone_limit),
            },
            DeskCheckKind::AutomationStopped { id, reason, note } => {
                PhoneCheckKind::AutomationStopped {
                    id: id.clone(),
                    reason: *reason,
                    note: note.as_deref().map(cut),
                }
            }
        };
        Self {
            id: check.id.clone(),
            thread: check.thread,
            in_thread: check.in_thread,
            title: check.title.clone(),
            since_unix_ms: check.since_unix_ms,
            what,
            folds: check.folds,
            automation: check.automation,
            asker: check.asker.clone(),
            device_bot: check.device_bot.clone(),
            lost: check.lost,
        }
    }
}

/// Even a frame too full for its row identifies the room to read.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneConversation {
    pub number: u64,
    pub rev: u64,
    /// Its row, whose state (working, blocked) moves without `rev`, so the
    /// phone's room says what the bot does now with no page read; absent
    /// past [`CONVERSATION_BUDGET`]. A phone before it lists no
    /// conversation, so the row stays out of `rows`, where that phone would
    /// take it for a source conversation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row: Option<PhoneThreadRow>,
}

/// One thread as a room's row draws it (B36): no first-post words past its
/// title, no file but their count, no session.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneThreadRow {
    pub number: u64,
    pub bot: String,
    pub at_unix_ms: u64,
    pub last_at_unix_ms: u64,
    /// When it or a session of a mission it stands for last moved
    /// (`DeskThreadRow::moved_at_unix_ms`), the time its row at work shows;
    /// a phone before it reads `last_at_unix_ms`.
    pub moved_at_unix_ms: u64,
    /// When the newest mission it has to read the end of closed
    /// (`DeskThreadRow::ended_at_unix_ms`); absent while none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at_unix_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_reply_at_unix_ms: Option<u64>,
    pub agent: Option<AdapterId>,
    /// The desktop row's title: Hide AI's short title once it named the
    /// thread (PRD bot-thread-analysis D-05, B22).
    pub title: String,
    /// The words a room's list draws for the post (B5): its first line, the
    /// title it had before Hide AI named it ([`post_title`]), so no more of
    /// the post reaches the phone than its title did; a phone that predates
    /// it draws `title`.
    ///
    /// [`post_title`]: crate::desk::thread_store::post_title
    pub text: String,
    /// The automation that posted it, by its name then (PRD bot-automation
    /// B9, B20), which the row names as the post's author; none for the
    /// operator's post.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub automation: Option<String>,
    /// The outside connection that posted it, by its name then (PRD
    /// external-connections B11, D-25), which the row names as the post's
    /// author as it names an automation; an older phone reads past it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The place it is its bot's source conversation of
    /// (`DeskThreadRow::source`, mission-156): the room's list leaves it out
    /// and its top line `외부 대화` opens it; an older phone reads
    /// past it and lists it as any thread.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<crate::model::DeskThreadSource>,
    /// Phones predating the room conversation hide every row with a source.
    /// These are posts, so keep them on those phones' lists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outside: Option<crate::model::DeskThreadSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<crate::model::DeskThreadOrigin>,
    pub files: u32,
    /// The last reply's line: Hide AI's one line about it, else its first
    /// line of words, else the letter it handed; none for a reply that only
    /// started a session.
    pub line: Option<PhoneThreadLine>,
    /// Hide AI's line for the turn its bot runs now, as the desktop's row
    /// has it (`DeskThreadRow::working_line`, PRD bot-thread-analysis B22);
    /// absent otherwise, so a phone that predates it reads nothing new.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub working_line: Option<String>,
    pub replies: u32,
    pub sessions: u32,
    pub state: DeskThreadState,
    /// Its seat runs a turn ■ ends (`DeskThreadRow::answering`); absent
    /// otherwise, so an older phone reads past it.
    #[serde(skip_serializing_if = "is_false")]
    pub answering: bool,
    pub wait: Option<u32>,
    pub unread: bool,
    pub mark: RowMark,
    pub mark_read: bool,
    pub blocked: Option<DeskThreadBlocked>,
    /// The usage limit its last turn stopped at (`DeskThreadRow::limit`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<DeskLimit>,
    /// Its stop left no answer unfinished (`DeskThreadRow::stop_settled`);
    /// absent otherwise, so an older phone reads past it.
    #[serde(skip_serializing_if = "is_false")]
    pub stop_settled: bool,
    /// What the sessions it started made, which its head draws as the
    /// desktop's does (`DeskThreadMade`, mission-135); absent while they
    /// made nothing, and from a Mac before it, whose phone head shows the
    /// replies alone.
    #[serde(skip_serializing_if = "PhoneThreadMade::is_empty")]
    pub made: PhoneThreadMade,
    /// The missions its row stands for, each worn as its chip
    /// (`DeskThreadRow::row_missions`, mission-147); absent while none, and
    /// from a Mac before it, whose Conductor rows stand on the list instead.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missions: Vec<String>,
    /// The work its agent started in the background that its record has not
    /// said ended (`DeskThreadRow::work`): the 도는 중 line of the tray over
    /// its box, the desktop's own counts and names; absent while it runs
    /// none, so a phone that predates it reads nothing new.
    #[serde(flatten)]
    pub work: DeskRunningWork,
    /// The bot that leads it when it is not its room's, the bots taking part
    /// and its talk between bots, as the desktop's row (PRD bot-to-bot-talk);
    /// absent while its room's bot alone takes part, so an older phone
    /// (protocol 6) reads past them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
    /// Its lead answers in the room's conversation (`DeskThreadRow::in_room`),
    /// as the desktop's row; an older phone reads past it and draws the
    /// thread under the operator's message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_room: Option<crate::model::DeskThreadInRoom>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<crate::model::DeskThreadParticipant>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub talk: Option<crate::model::DeskThreadTalk>,
    /// The bots of other devices it names, and the device it waits for to
    /// connect again, as the desktop's row (PRD bot-other-device); absent
    /// otherwise, so an older phone reads past them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub device_bots: Vec<crate::model::DeskDeviceBot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reconnecting: Option<crate::model::DeskReconnecting>,
    /// Where its conversation stands (`DeskThreadRow::stand`); absent while
    /// the core does not know it, so an older phone reads past it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub stand: String,
    /// Moves on every change of the thread, so a phone holding its page
    /// reads it again.
    pub rev: u64,
}

/// What a thread's sessions made as the phone is sent it: no View's file,
/// page, checkout or device, which its 볼 것 list reads by the thread and the
/// View's id (`thread_looks`); no project and no session's pane; each pull
/// request as every PR list draws it, which the phone's PR list finds by its
/// address.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PhoneThreadMade {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<PhoneMadeView>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missions: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pulls: Vec<SessionPull>,
}

impl PhoneThreadMade {
    fn is_empty(&self) -> bool {
        self.outputs.is_empty() && self.missions.is_empty() && self.pulls.is_empty()
    }

    fn of(made: &DeskThreadMade) -> Self {
        PhoneThreadMade {
            outputs: made
                .outputs
                .iter()
                .map(|one| PhoneMadeView {
                    id: one.output.id.clone(),
                    kind: one.output.kind,
                    // A file's or a diff's View by its file alone, as the
                    // phone's list of them names it: the desktop's tab says
                    // which side a diff compares, in English.
                    label: one.output.path.as_deref().map_or_else(
                        || one.output.label.clone(),
                        |path| hide_platform::path::wire_name(path).to_owned(),
                    ),
                    seen: one.output.seen,
                })
                .collect(),
            more: made.more,
            missions: made.missions.clone(),
            pulls: made.pulls.iter().map(|one| one.pull.clone()).collect(),
        }
    }
}

/// A View a thread's sessions or its bot opened, by its id, kind and name.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneMadeView {
    pub id: String,
    pub kind: DeskOutputKind,
    pub label: String,
    pub seen: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PhoneThreadLine {
    Text { text: String },
    Handed { name: String, line: String },
}

/// A bot's 내 차례 line (B37): the desktop's `desk_threads.asks` entry, the
/// pane of a session it names left on the Mac.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneBotAsk {
    pub id: String,
    pub thread: u64,
    pub bot: String,
    pub title: String,
    pub since_unix_ms: u64,
    pub ask: PhoneBotAskKind,
    /// The bot that asks when not the room's own, whose face the line
    /// wears, the thread a guest's card stands in, and whether `3번 더`
    /// stands on it (PRD bot-to-bot-talk); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asker: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_thread: Option<u64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    /// `asker` when it is a bot of another device, and whether Hide asks
    /// about work that went when that device stopped, as the desktop's line
    /// (PRD bot-other-device); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_bot: Option<crate::model::DeskDeviceBot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lost: Option<crate::model::DeskLostWork>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PhoneBotAskKind {
    Approval {
        card: crate::model::DeskCardKind,
    },
    Question {
        line: String,
    },
    Bot {
        line: String,
    },
    Session {
        name: String,
        line: String,
        /// What stopped it on a screen only a person ends, which the phone
        /// words in place of `line`.
        #[serde(skip_serializing_if = "Option::is_none")]
        subject: Option<crate::model::AskSubject>,
        /// What it waits on (`DeskThreadAskKind::Session::asks`), which the
        /// phone words after the name while `line` says nothing.
        #[serde(skip_serializing_if = "Option::is_none")]
        asks: Option<crate::model::DeskAskKind>,
    },
    /// A mission the thread's session conducts asks (with-hide/hide#3802):
    /// the phone answers it on the mission's page, which `mission` opens.
    Mission {
        mission: String,
        title: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        line: Option<String>,
    },
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

impl PhoneBots {
    /// The phone's bots from the core's sections; none before the core sent
    /// them or while Hide Bot is off.
    pub fn project(desk: Option<&DeskSnapshot>, threads: Option<&DeskThreadsSection>) -> Self {
        let Some(desk) = desk.filter(|desk| desk.settings.enabled) else {
            return Self::default();
        };
        let empty = DeskThreadsSection::default();
        let threads = threads.unwrap_or(&empty);
        let mut bots: Vec<PhoneBot> = desk
            .bots
            .iter()
            .map(|bot| PhoneBot {
                sources: phone_sources(&threads.sources)
                    .filter(|row| row.bot == bot.id)
                    .map(|row| row.number)
                    .collect(),
                ..phone_bot(
                    bot,
                    &desk.agents,
                    threads.bots.iter().find(|of| of.bot == bot.id),
                )
            })
            .collect();
        let mut room = CONVERSATION_BUDGET;
        for bot in &mut bots {
            let of = threads.bots.iter().find(|of| of.bot == bot.id);
            let Some((held, row)) = bot
                .conversation
                .as_mut()
                .zip(of.and_then(|of| of.conversation.as_ref()))
            else {
                continue;
            };
            let row = PhoneThreadRow::of(row);
            let cost = wire_len(&row);
            if cost <= room {
                room -= cost;
                held.row = Some(row);
            }
        }
        let listed = |bot: &str| bots.iter().any(|one| one.id == bot);
        let mut rows: Vec<PhoneThreadRow> = threads
            .live_rows
            .iter()
            .chain(&threads.rows)
            .filter(|row| listed(&row.bot))
            .map(PhoneThreadRow::of)
            .collect();
        rows.sort_by_key(|row| row.number);
        rows.dedup_by_key(|row| row.number);
        // A bot's source conversations, which its room's list leaves out and
        // its top line opens (mission-156, frame ⑨): one a bot and place
        // (`phone_sources`), they take the budget before the list's rows,
        // since no list page reads them back; one past it still opens by its
        // number, which its bot carries (`PhoneBot::sources`, review S12).
        // One to read comes whatever its place's newest is, and last, which
        // keeps it longest: its line of 읽을 것 is drawn from its row alone.
        let to_read = |row: &&DeskThreadRow| threads.reads.contains(&row.number);
        let mut sources: Vec<PhoneThreadRow> = phone_sources(&threads.sources)
            .filter(|row| !to_read(row))
            .chain(threads.sources.iter().filter(to_read))
            .filter(|row| listed(&row.bot))
            .map(PhoneThreadRow::of)
            .collect();
        let lines = |asks: &[DeskThreadAsk]| -> Vec<PhoneBotAsk> {
            asks.iter()
                .filter(|ask| listed(&ask.bot))
                .map(phone_ask)
                .collect()
        };
        let (asks, resting) = (lines(&threads.asks), lines(&threads.resting));
        // What an agent's state names (an install's last line, a Node
        // version) stays on the Mac with every other path and log line.
        let (mut agents, mut added_agents): (Vec<DeskAgentSnapshot>, Vec<DeskAgentSnapshot>) = desk
            .agents
            .iter()
            .map(|agent| DeskAgentSnapshot {
                detail: None,
                ..agent.clone()
            })
            .partition(|agent| agent.id.key().is_some());
        bound_checks(&mut bots, CHECKS_BUDGET);
        let mut beside = wire_len(&bots)
            + wire_len(&agents)
            + wire_len(&added_agents)
            + wire_len(&asks)
            + wire_len(&resting)
            + wire_len(&desk.device_bots);
        // The agent lists alone can fill a frame before any rows are sent.
        // Keep whole accounts, preferring a bot's current pick. A list
        // omitted for space must not advertise a load that would be a no-op.
        if beside > LIST_BUDGET {
            let mut accounts = Vec::new();
            for agent in agents.iter_mut().chain(&mut added_agents) {
                for profile in agent.profiles.iter_mut().flatten() {
                    if profile.models.is_empty() && profile.efforts.is_empty() {
                        continue;
                    }
                    let picked = bots.iter().any(|bot| {
                        bot.selection.agent == Some(agent.id)
                            && bot.selection.profile.as_deref() == Some(profile.id.as_str())
                    });
                    accounts.push((picked, profile));
                }
            }
            accounts.sort_by_key(|(picked, _)| *picked);
            for (_, profile) in accounts {
                let before = wire_len(&*profile);
                profile.models.clear();
                profile.efforts.clear();
                profile.model_list = None;
                beside -= before - wire_len(&*profile);
                if beside <= LIST_BUDGET {
                    break;
                }
            }
        }
        let budget = LIST_BUDGET.saturating_sub(beside);
        let dropped_sources = fit(&mut sources, budget);
        if dropped_sources > 0 {
            crate::diagnostic!(serde_json::json!({
                "component": "phone", "kind": "phone.source_rows_cut",
                "dropped": dropped_sources,
            }));
        }
        let before: Vec<String> = rows.iter().map(|row| row.bot.clone()).collect();
        let omitted = fit(&mut rows, budget.saturating_sub(wire_len(&sources)));
        rows.extend(sources);
        rows.sort_by_key(|row| row.number);
        // A bot whose rows the budget dropped has older threads its room
        // reads by `list`, as one past the section's newest has.
        for dropped in &before[..omitted] {
            if let Some(bot) = bots.iter_mut().find(|bot| &bot.id == dropped) {
                bot.more = true;
            }
        }
        Self {
            bots,
            agents,
            added_agents,
            rows,
            omitted,
            asks,
            resting,
            unreadable: threads.unreadable,
            device_bots: desk.device_bots.clone(),
        }
    }

    pub fn bot(&self, id: &str) -> Option<&PhoneBot> {
        self.bots.iter().find(|bot| bot.id == id)
    }

    pub fn row(&self, number: u64) -> Option<&PhoneThreadRow> {
        self.rows.iter().find(|row| row.number == number)
    }
}

/// Keeps the newest rows within `budget` bytes of JSON, dropping the oldest
/// first, and answers how many it dropped.
fn fit(rows: &mut Vec<PhoneThreadRow>, budget: usize) -> usize {
    let mut total = 0;
    let kept = rows
        .iter()
        .rev()
        .take_while(|row| {
            total += wire_len(row) + 1;
            total <= budget
        })
        .count();
    let dropped = rows.len() - kept;
    rows.drain(..dropped);
    dropped
}

fn phone_bot(
    bot: &DeskBotSnapshot,
    agents: &[DeskAgentSnapshot],
    threads: Option<&DeskBotThreads>,
) -> PhoneBot {
    let selection = &bot.selection;
    let agent = selection.agent.or(bot.agent);
    let offered = agents.iter().find(|one| Some(one.id) == agent);
    // A model or effort the agent's list names reads as that name; one it
    // does not list yet reads as the value itself.
    let (model, effort, profile) = if selection.agent.is_some() {
        (&selection.model, &selection.effort, &selection.profile)
    } else {
        (&bot.model, &bot.effort, &bot.profile)
    };
    let lists = offered.and_then(|agent| {
        if let Some(id) = profile {
            let account = agent.profiles.as_ref()?.iter().find(|p| p.id == *id)?;
            Some((&account.models, &account.efforts))
        } else {
            Some((&agent.models, &agent.efforts))
        }
    });
    let label = |value: &Option<String>, list: Option<&Vec<crate::model::DeskChoiceSnapshot>>| {
        value.as_ref().map(|value| {
            list.and_then(|list| list.iter().find(|choice| &choice.id == value))
                .map_or_else(|| value.clone(), |choice| choice.label.clone())
        })
    };
    PhoneBot {
        id: bot.id.clone(),
        rows_rev: threads.map_or(0, |of| of.rows_rev),
        name: bot.name.clone(),
        default: bot.default,
        look: bot.look,
        agent,
        model: label(model, lists.map(|(models, _)| models)),
        effort: label(effort, lists.map(|(_, efforts)| efforts)),
        selection: selection.clone(),
        unread: threads.is_some_and(|of| of.unread),
        turn: threads.is_some_and(|of| of.turn),
        counts: threads.map(|of| of.counts).unwrap_or_default(),
        more: threads.is_some_and(|of| of.more),
        sources: Vec::new(),
        conversation: threads.and_then(|of| of.conversation.as_ref()).map(|row| {
            PhoneConversation {
                number: row.number,
                rev: row.rev,
                row: None,
            }
        }),
        listed: threads.map_or(0, |of| of.listed),
        outside: threads.map(|of| of.outside.clone()).unwrap_or_default(),
        outside_more: threads.map_or(0, |of| of.outside_more),
        checks: threads.map_or_else(Vec::new, |of| {
            of.checks.iter().map(PhoneCheck::of).collect()
        }),
        checks_more: 0,
        role: bot.role.as_deref().map(cut),
    }
}

impl PhoneThreadRow {
    /// A row of the core's, as a phone's room draws it.
    pub fn of(row: &DeskThreadRow) -> Self {
        let line = match (&row.summary, &row.preview) {
            (Some(summary), _) => Some(PhoneThreadLine::Text { text: cut(summary) }),
            (None, Some(DeskThreadPreview::Text { text })) => {
                Some(PhoneThreadLine::Text { text: cut(text) })
            }
            (None, Some(DeskThreadPreview::Handed { name, line })) => {
                Some(PhoneThreadLine::Handed {
                    name: name.clone(),
                    line: cut(line),
                })
            }
            (None, Some(DeskThreadPreview::Job { .. }) | None) => None,
        };
        use crate::model::DeskThreadSource::{Conversation, Hotkey};
        let (source, outside) = match row.source {
            Some(Conversation | Hotkey) => (row.source, None),
            other => (None, other),
        };
        PhoneThreadRow {
            number: row.number,
            bot: row.bot.clone(),
            at_unix_ms: row.at_unix_ms,
            last_at_unix_ms: row.last_at_unix_ms,
            moved_at_unix_ms: row.moved_at_unix_ms,
            ended_at_unix_ms: row.ended_at_unix_ms,
            last_reply_at_unix_ms: row.last_reply_at_unix_ms,
            agent: row.agent,
            title: pathless(&row.title),
            text: pathless(&crate::desk::thread_store::post_title(
                &row.opener,
                &row.text,
            )),
            automation: match &row.opener {
                crate::model::DeskThreadOpener::Automation { name, .. } => Some(name.clone()),
                crate::model::DeskThreadOpener::Operator { .. }
                | crate::model::DeskThreadOpener::Bot { .. }
                | crate::model::DeskThreadOpener::Connection { .. } => None,
            },
            from: row.opener.program().map(str::to_owned),
            source,
            outside,
            origin: row.origin,
            connection: row.opener.connection_name().map(str::to_owned),
            files: row.files,
            line,
            working_line: row.working_line.as_deref().map(pathless),
            replies: row.replies,
            sessions: row.sessions,
            state: row.state,
            answering: row.answering,
            wait: row.wait,
            unread: row.unread,
            mark: row.mark,
            mark_read: row.mark_read,
            blocked: row.blocked,
            limit: row.limit.clone().map(phone_limit),
            stop_settled: row.stop_settled,
            made: PhoneThreadMade::of(&row.made),
            missions: row.row_missions.clone(),
            work: row.work.clone(),
            lead: row.lead.clone(),
            in_room: row.in_room.clone(),
            participants: row.participants.clone(),
            talk: row.talk.clone(),
            device_bots: row.device_bots.clone(),
            reconnecting: row.reconnecting.clone(),
            stand: row.stand.clone(),
            rev: row.rev,
        }
    }
}

fn phone_ask(ask: &DeskThreadAsk) -> PhoneBotAsk {
    PhoneBotAsk {
        id: ask.id.clone(),
        thread: ask.thread,
        bot: ask.bot.clone(),
        title: ask.title.clone(),
        since_unix_ms: ask.since_unix_ms,
        ask: phone_ask_kind(&ask.ask),
        asker: ask.asker.clone(),
        in_thread: ask.in_thread,
        more: ask.more,
        device_bot: ask.device_bot.clone(),
        lost: ask.lost,
    }
}

/// What a thread asks as the phone is sent it, a 내 차례 line and a thread's
/// page alike: its words cut to one line, the pane of a session it names left
/// on the Mac.
pub(super) fn phone_ask_kind(ask: &DeskThreadAskKind) -> PhoneBotAskKind {
    match ask {
        DeskThreadAskKind::Approval { card } => PhoneBotAskKind::Approval { card: *card },
        DeskThreadAskKind::Question { line } => PhoneBotAskKind::Question { line: cut(line) },
        DeskThreadAskKind::Bot { line } => PhoneBotAskKind::Bot { line: cut(line) },
        DeskThreadAskKind::Session {
            name,
            line,
            subject,
            asks,
            ..
        } => PhoneBotAskKind::Session {
            name: name.clone(),
            line: cut(line),
            subject: subject.clone(),
            asks: *asks,
        },
        DeskThreadAskKind::Mission {
            mission,
            title,
            line,
        } => PhoneBotAskKind::Mission {
            mission: mission.clone(),
            title: cut(title),
            line: line.as_deref().map(cut),
        },
    }
}

/// Holds what waits over every bot's box to `budget` ([`CHECKS_BUDGET`]).
fn bound_checks(bots: &mut [PhoneBot], budget: usize) {
    let mut order: Vec<(u64, usize, usize)> = Vec::new();
    for (bot, of) in bots.iter().enumerate() {
        let checks = of.checks.iter().enumerate();
        order.extend(checks.map(|(at, check)| (check.since_unix_ms, bot, at)));
    }
    order.sort_unstable();
    let mut spent = 0;
    let mut out = Vec::new();
    for (_, bot, at) in order {
        let check = &mut bots[bot].checks[at];
        if spent + wire_len(&*check) > budget
            && let PhoneCheckKind::Question {
                question,
                choices,
                writes,
                cut: short,
                ..
            } = &mut check.what
        {
            *question = cut(question);
            choices.clear();
            *writes = false;
            *short = true;
        }
        spent += wire_len(&*check);
        if spent > budget * 2 {
            out.push((bot, at));
        }
    }
    if out.is_empty() {
        return;
    }
    crate::diagnostic!(serde_json::json!({
        "component": "phone", "kind": "phone.checks_cut", "dropped": out.len(),
    }));
    out.sort_unstable();
    for (bot, at) in out.into_iter().rev() {
        bots[bot].checks.remove(at);
        bots[bot].checks_more += 1;
    }
}

/// The first line of `text`, at most [`LINE_CHARS`] characters.
fn cut(text: &str) -> String {
    pathless(text)
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(LINE_CHARS)
        .collect()
}

/// A bot's source conversations as the phone takes them: one a bot and
/// place, the one that moved last (`desk_threads.sources` holds a bot's many
/// Hide & Peek conversations newest first), which its room's top line opens;
/// the rest would push the room's own threads out of the frame (review O8).
fn phone_sources(sources: &[DeskThreadRow]) -> impl Iterator<Item = &DeskThreadRow> {
    let mut seen: Vec<(&str, Option<crate::model::DeskThreadSource>)> = Vec::new();
    sources.iter().filter(move |row| {
        let place = (row.bot.as_str(), row.source);
        let first = !seen.contains(&place);
        if first {
            seen.push(place);
        }
        first
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        DeskAgentState, DeskAttachment, DeskBotAnimal, DeskBotColor, DeskBotProject, DeskCardKind,
        DeskChoiceSnapshot, DeskLane, DeskSelection, DeskSettings, DeskThreadOpener,
    };

    fn bot(id: &str, default: bool) -> DeskBotSnapshot {
        DeskBotSnapshot {
            id: id.into(),
            name: format!("bot {id}"),
            default,
            look: (!default).then_some(DeskBotLook {
                animal: DeskBotAnimal::Penguin,
                color: DeskBotColor::Teal,
            }),
            look_picked: false,
            photo: Some(DeskAttachment {
                name: "face.png".into(),
                bytes: 1,
                path: "/secret/desk/face.png".into(),
            }),
            agent: Some(AdapterId::CLAUDE),
            model: Some("opus".into()),
            effort: Some("high".into()),
            profile: None,
            selection: DeskSelection::default(),
            project: Some(DeskBotProject {
                id: "/secret/project".into(),
                name: "secret-project".into(),
                gone: false,
            }),
            words: "secret words".into(),
            answer_style: "secret style".into(),
            memory: true,
            memory_problem: None,
            threads: 1,
            running: 0,
            role: None,
            talk_limit: crate::desk::thread_store::talk::TALK_LIMIT_DEFAULT,
        }
    }

    #[test]
    fn the_phone_names_a_model_from_its_own_profile_only() {
        let mut bot = bot("hide", true);
        bot.selection.agent = Some(AdapterId::CLAUDE);
        bot.selection.model = Some("opus".into());
        bot.selection.profile = Some("work".into());
        let mut desk = desk(true, vec![]);
        assert_eq!(
            phone_bot(&bot, &desk.agents, None).model.as_deref(),
            Some("opus")
        );
        let mut model = desk.agents[0].models[0].clone();
        model.label = "Work model".into();
        desk.agents[0].profiles = Some(vec![crate::model::DeskAgentProfileSnapshot {
            id: "work".into(),
            name: "Work".into(),
            signed_in: true,
            model_list: Some(crate::model::DeskModelList::Idle),
            models: vec![model],
            efforts: vec![],
            refused: None,
            login_blocked: false,
            cli_default_model: None,
            default_efforts: Default::default(),
        }]);
        assert_eq!(
            phone_bot(&bot, &desk.agents, None).model.as_deref(),
            Some("Work model")
        );
    }

    #[test]
    fn profile_lists_leave_a_sendable_frame_and_favor_the_selected_account() {
        let mut chosen = bot("hide", true);
        chosen.selection.agent = Some(AdapterId::CLAUDE);
        chosen.selection.profile = Some("p0".into());
        let mut desk = desk(true, vec![chosen]);
        let agent = &mut desk.agents[0];
        let mut model = agent.models[0].clone();
        model.label = "m".repeat(96);
        agent.model_list = Some(crate::model::DeskModelList::Idle);
        agent.profiles = Some(
            (0..64)
                .map(|n| crate::model::DeskAgentProfileSnapshot {
                    id: format!("p{n}"),
                    name: format!("Profile {n}"),
                    signed_in: true,
                    model_list: agent.model_list,
                    models: vec![model.clone(); 64],
                    efforts: agent.efforts.clone(),
                    refused: None,
                    login_blocked: false,
                    cli_default_model: None,
                    default_efforts: Default::default(),
                })
                .collect(),
        );
        assert!(wire_len(&desk.agents) > LIST_BUDGET);
        let frame = PhoneBots::project(Some(&desk), None);
        assert!(wire_len(&frame) <= super::super::FRAME_LIMIT);
        let profiles = frame.agents[0].profiles.as_ref().unwrap();
        assert_eq!(profiles[0].models.len(), 64);
        assert!(!profiles[0].efforts.is_empty());
        assert!(profiles[1].models.is_empty());
        assert!(profiles[1].efforts.is_empty());
        assert!(profiles[1].model_list.is_none());
        assert_eq!(
            desk.agents[0].profiles.as_ref().unwrap()[1].models.len(),
            64
        );
    }

    fn desk(enabled: bool, bots: Vec<DeskBotSnapshot>) -> DeskSnapshot {
        DeskSnapshot {
            selection: DeskSelection::default(),
            agents: vec![DeskAgentSnapshot {
                model_list: None,
                id: AdapterId::CLAUDE,
                label: "Claude Code".into(),
                state: DeskAgentState::Ready,
                detail: None,
                signed_in: Some(true),
                login_command: "claude login".into(),
                models: vec![DeskChoiceSnapshot {
                    id: "opus".into(),
                    label: "Opus 5.5".into(),
                    runs: None,
                    cli_default: false,
                    default_effort: None,
                }],
                efforts: vec![DeskChoiceSnapshot {
                    id: "high".into(),
                    label: "High".into(),
                    runs: None,
                    cli_default: false,
                    default_effort: None,
                }],
                profiles: Some(Vec::new()),
                who: None,
            }],
            settings: DeskSettings {
                enabled,
                ..DeskSettings::default()
            },
            lane: DeskLane::default(),
            bots,
            spoken_posts: true,
            bot_talk: true,
            thread_bots: crate::model::DESK_THREAD_BOTS_MAX,
            device_bots: Vec::new(),
        }
    }

    #[test]
    fn a_bot_s_role_reaches_the_phone_and_an_empty_one_writes_no_key() {
        let mut marketing = bot("b2", false);
        marketing.role = Some("영상, 공지, 블로그 글을 맡아요".into());
        let bots = PhoneBots::project(Some(&desk(true, vec![bot("hide", true), marketing])), None);
        assert_eq!(
            bots.bot("b2").unwrap().role.as_deref(),
            Some("영상, 공지, 블로그 글을 맡아요")
        );
        let wire = serde_json::to_value(&bots).unwrap();
        // A bot with no role writes no key an older phone would meet.
        assert!(wire["bots"][0].get("role").is_none());
    }

    #[test]
    fn older_phones_keep_outside_posts_on_the_list() {
        use crate::model::DeskThreadSource::*;
        let mut thread = row(1, "hide");
        for source in [Connection, Program, Terminal, Hotkey, Conversation] {
            thread.source = Some(source);
            let wire = serde_json::to_value(PhoneThreadRow::of(&thread)).unwrap();
            if matches!(source, Hotkey | Conversation) {
                assert_eq!(wire["source"], serde_json::json!(source));
                assert!(wire.get("outside").is_none());
            } else {
                assert!(wire.get("source").is_none());
                assert_eq!(wire["outside"], serde_json::json!(source));
            }
        }
    }

    fn row(number: u64, bot: &str) -> DeskThreadRow {
        DeskThreadRow {
            number,
            bot: bot.into(),
            opener: DeskThreadOpener::default(),
            source: None,
            origin: None,
            at_unix_ms: number,
            last_at_unix_ms: number,
            moved_at_unix_ms: number,
            ended_at_unix_ms: None,
            operator_at_unix_ms: None,
            last_reply_at_unix_ms: None,
            agent: Some(AdapterId::CLAUDE),
            title: format!("thread {number}"),
            text: "첫 줄\nsecret first post past its title".into(),
            text_cut: false,
            working_line: None,
            files: 1,
            attachments: vec![DeskAttachment {
                name: "a.png".into(),
                bytes: 1,
                path: "/secret/desk/a.png".into(),
            }],
            preview: Some(DeskThreadPreview::Text {
                text: "first line\nsecond line".into(),
            }),
            summary: None,
            replies: 2,
            projects: Vec::new(),
            projects_cut: false,
            sessions: 1,
            running: 0,
            ending: None,
            work: Default::default(),
            state: DeskThreadState::Done,
            answering: false,
            wait: None,
            waiting_since_unix_ms: None,
            unread: false,
            mark: RowMark::Quiet,
            mark_read: false,
            blocked: None,
            limit: None,
            stop_settled: false,
            made: DeskThreadMade::default(),
            asking_missions: Vec::new(),
            missions: Vec::new(),
            row_missions: Vec::new(),
            child_work: Default::default(),
            stand: "3:12/".into(),
            rev: number,
            lead: None,
            in_room: None,
            participants: Vec::new(),
            talk: None,
            device_bots: Vec::new(),
            reconnecting: None,
        }
    }

    /// PRD bot-other-device 4 (옛 버전): the fields for bots of other devices
    /// stand only where there is one, so an older phone and an older Mac's
    /// window read every other frame as they did; where there is one the
    /// phone gets the desktop's own.
    #[test]
    fn bots_of_other_devices_add_no_field_where_there_are_none_and_reach_the_phone_where_there_are()
    {
        const NEW: [&str; 5] = [
            "\"device_bots\"",
            "\"reconnecting\"",
            "\"device_bot\"",
            "\"lost\"",
            "\"unreachable\"",
        ];
        let plain = desk(true, vec![bot("hide", true)]);
        let section = DeskThreadsSection {
            rows: vec![row(1, "hide")],
            ..DeskThreadsSection::default()
        };
        let phone = PhoneBots::project(Some(&plain), Some(&section));
        for wire in [
            serde_json::to_string(&plain).unwrap(),
            serde_json::to_string(&section).unwrap(),
            serde_json::to_string(&phone).unwrap(),
        ] {
            for field in NEW {
                assert!(!wire.contains(field), "{field} in {wire}");
            }
        }

        let there = crate::model::DeskDeviceBot {
            id: "core:mini:bot:b3".into(),
            device_id: "mini".into(),
            device: "맥미니".into(),
            name: "빌드".into(),
            look: None,
            role: Some("밤마다 빌드해요.".into()),
            unreachable: Some(crate::model::DeskBotUnreachable::NotConnected),
        };
        let desk = DeskSnapshot {
            device_bots: vec![there.clone()],
            ..plain
        };
        let waits = crate::model::DeskReconnecting {
            device_id: "mini".into(),
            device: "맥미니".into(),
        };
        let in_room = crate::model::DeskThreadInRoom {
            answers: vec![crate::model::DeskRoomAnswer { item: 9, reply: 2 }],
            current: true,
        };
        let section = DeskThreadsSection {
            rows: vec![DeskThreadRow {
                lead: Some(there.id.clone()),
                device_bots: vec![there.clone()],
                reconnecting: Some(waits.clone()),
                in_room: Some(in_room.clone()),
                ..row(1, "hide")
            }],
            ..DeskThreadsSection::default()
        };
        let phone = PhoneBots::project(Some(&desk), Some(&section));
        assert_eq!(phone.device_bots, std::slice::from_ref(&there));
        assert_eq!(phone.rows[0].device_bots, [there]);
        assert_eq!(phone.rows[0].reconnecting, Some(waits));
        assert_eq!(phone.rows[0].in_room, Some(in_room));
        assert_eq!(
            serde_json::to_value(&phone.device_bots).unwrap(),
            serde_json::json!([{"id": "core:mini:bot:b3", "device_id": "mini",
                "device": "맥미니", "name": "빌드", "role": "밤마다 빌드해요.",
                "unreachable": "not_connected"}])
        );
    }

    /// mission-135: what a thread's sessions made reaches the phone without
    /// a View's path, page, checkout or device, a file's View named by its
    /// file alone whatever its tab says, and with each pull request as every
    /// PR list draws it.
    #[test]
    fn a_rows_made_reaches_the_phone_without_a_path() {
        use crate::model::{DeskJobOutput, DeskThreadOutput, DeskThreadPull, PrState};
        let mut thread = row(1, "hide");
        let view = |id: &str, kind: DeskOutputKind, url: Option<&str>| DeskThreadOutput {
            output: DeskJobOutput {
                id: id.into(),
                kind,
                label: format!("{id} label"),
                thumb: None,
                seen: false,
                pr_state: None,
                device_id: Some("this".into()),
                checkout: Some("/secret/work".into()),
                path: (kind == DeskOutputKind::Doc).then(|| "/secret/work/a.md".into()),
                url: url.map(str::to_owned),
            },
            project: Some("project-1".into()),
        };
        thread.made = DeskThreadMade {
            outputs: vec![
                view("v1", DeskOutputKind::Doc, None),
                view(
                    "v2",
                    DeskOutputKind::Page,
                    Some("file:///secret/work/page.html"),
                ),
            ],
            more: true,
            missions: vec!["mission-1".into()],
            pulls: vec![DeskThreadPull {
                pull: SessionPull {
                    url: "https://example.com/o/r/pull/8".into(),
                    number: 8,
                    title: "Fix login".into(),
                    state: PrState::Pending,
                    own: true,
                    holders: vec!["agent".into()],
                    stale: false,
                    last_read_at_unix_ms: None,
                    reference: None,
                },
                pane: "p1".into(),
            }],
            cut: false,
        };
        let wire = serde_json::to_value(PhoneThreadRow::of(&thread)).unwrap();
        assert_eq!(
            wire["made"],
            serde_json::json!({
                "outputs": [
                    {"id": "v1", "kind": "doc", "label": "a.md", "seen": false},
                    {"id": "v2", "kind": "page", "label": "v2 label", "seen": false},
                ],
                "more": true,
                "missions": ["mission-1"],
                "pulls": [{"url": "https://example.com/o/r/pull/8", "number": 8, "title": "Fix login", "state": "pending", "own": true, "holders": ["agent"], "stale": false, "last_read_at_unix_ms": null, "reference": null}],
            })
        );
        // A thread whose sessions made nothing sends no field, as a Mac before it.
        let wire = serde_json::to_value(PhoneThreadRow::of(&row(2, "hide"))).unwrap();
        assert!(wire.get("made").is_none());
    }

    /// mission-135 tray-phone: the work a thread's agent runs in the
    /// background reaches the phone as the desktop's row counts and names it,
    /// for the tray's 도는 중 line; a thread that runs none sends no field.
    #[test]
    fn a_rows_background_work_reaches_the_phone_as_the_desktops() {
        use crate::model::{DeskRunningWork, SubagentRowSnapshot};
        let mut thread = row(1, "hide");
        let named = |id: &str, task: &str| -> SubagentRowSnapshot {
            serde_json::from_value(
                serde_json::json!({"id": id, "task": task, "started_unix_ms": 4}),
            )
            .unwrap()
        };
        thread.work = DeskRunningWork {
            subagents: 2,
            subagent_rows: vec![named("a1", "찾기")],
            background: 1,
            background_rows: vec![named("b1", "pnpm test")],
        };
        let wire = serde_json::to_value(PhoneThreadRow::of(&thread)).unwrap();
        assert_eq!(
            (
                &wire["subagents"],
                &wire["subagent_rows"][0]["task"],
                &wire["background"],
                &wire["background_rows"][0]["task"]
            ),
            (
                &serde_json::json!(2),
                &serde_json::json!("찾기"),
                &serde_json::json!(1),
                &serde_json::json!("pnpm test")
            )
        );
        let none = serde_json::to_value(PhoneThreadRow::of(&row(2, "hide"))).unwrap();
        assert!(
            none.get("subagents").is_none() && none.get("background").is_none(),
            "{none}"
        );
    }

    /// B35: with Hide Bot off the phone gets no bot, so it draws no bot tab,
    /// even while the core still keeps the section from before.
    #[test]
    fn hide_bot_off_lists_no_bot() {
        let threads = DeskThreadsSection {
            rows: vec![row(1, "hide")],
            ..DeskThreadsSection::default()
        };
        let off = PhoneBots::project(Some(&desk(false, vec![bot("hide", true)])), Some(&threads));
        assert_eq!(off, PhoneBots::default());
        assert_eq!(
            PhoneBots::project(None, Some(&threads)),
            PhoneBots::default()
        );
    }

    /// B36, B37: the bots with their dots and counts, every listed row
    /// once, oldest first, and the 내 차례 lines, as the core decided them;
    /// no path, project, words, first post past its first line or session
    /// pane reaches the phone.
    #[test]
    fn the_phone_gets_the_bots_rows_and_asks_and_nothing_private() {
        let threads = DeskThreadsSection {
            rows: vec![row(5, "b1"), row(7, "hide")],
            live_rows: vec![row(2, "b1"), row(5, "b1")],
            asks: vec![DeskThreadAsk {
                id: "desk:2:9".into(),
                thread: 2,
                bot: "b1".into(),
                title: "thread 2".into(),
                since_unix_ms: 3,
                menu: Default::default(),
                missions: Vec::new(),
                ask: DeskThreadAskKind::Session {
                    name: "release-check".into(),
                    pane_id: "secret-pane".into(),
                    line: "서명 키를 새로 만들까요?".into(),
                    subject: None,
                    asks: None,
                },
                screen: None,
                more: false,
                asker: None,
                in_thread: None,
                device_bot: None,
                lost: None,
            }],
            bots: vec![DeskBotThreads {
                bot: "b1".into(),
                rows_rev: 99,
                unread: true,
                turn: true,
                counts: DeskThreadCounts {
                    asking: 1,
                    reads: 1,
                    active: 2,
                },
                more: true,
                listed: 120,
                outside: vec![DeskOutsidePlace {
                    place: crate::model::DeskThreadSource::Program,
                    id: None,
                    name: Some("Hermes".into()),
                    threads: 3,
                    last_at_unix_ms: 8,
                    last_words: None,
                }],
                ..DeskBotThreads::default()
            }],
            ..DeskThreadsSection::default()
        };
        let bots = PhoneBots::project(
            Some(&desk(true, vec![bot("hide", true), bot("b1", false)])),
            Some(&threads),
        );
        let ids: Vec<&str> = bots.bots.iter().map(|bot| bot.id.as_str()).collect();
        assert_eq!(ids, ["hide", "b1"]);
        let made = bots.bot("b1").unwrap();
        assert!(made.unread && made.turn && made.more);
        assert_eq!(made.rows_rev, 99);
        assert_eq!((made.listed, made.outside[0].threads), (120, 3));
        assert_eq!((made.counts.asking, made.counts.active), (1, 2));
        assert_eq!(
            (made.model.as_deref(), made.effort.as_deref()),
            (Some("Opus 5.5"), Some("High")),
            "the agent's own names for its model and effort"
        );
        assert!(bots.bot("hide").unwrap().look.is_none());
        let numbers: Vec<u64> = bots.rows.iter().map(|row| row.number).collect();
        assert_eq!(numbers, [2, 5, 7]);
        assert_eq!(
            bots.row(2).unwrap().line,
            Some(PhoneThreadLine::Text {
                text: "first line".into()
            })
        );
        assert_eq!(
            bots.asks[0].ask,
            PhoneBotAskKind::Session {
                name: "release-check".into(),
                line: "서명 키를 새로 만들까요?".into(),
                subject: None,
                asks: None,
            }
        );
        // The list draws the post's first line, which Hide AI's title does
        // not replace (PRD bot-thread-analysis B5, B22).
        assert_eq!(bots.row(5).unwrap().text, "첫 줄");
        let wire = serde_json::to_string(&bots).unwrap();
        for private in ["secret", "/desk/", "face.png", "\"menu\""] {
            assert!(!wire.contains(private), "{private} in {wire}");
        }
    }

    /// mission-135 phone (notice map hole 6): a question the operator read
    /// reaches the phone with its words, as the desktop rests it, its
    /// session's pane left on the Mac; one of a bot the phone does not list
    /// does not.
    #[test]
    fn the_phone_gets_the_read_questions_words_without_their_pane() {
        let resting = |thread: u64, bot: &str| DeskThreadAsk {
            id: format!("desk:{thread}:1"),
            thread,
            bot: bot.into(),
            title: format!("thread {thread}"),
            since_unix_ms: 3,
            menu: Default::default(),
            missions: Vec::new(),
            ask: DeskThreadAskKind::Session {
                name: "release-check".into(),
                pane_id: "secret-pane".into(),
                line: "서명 키를 새로 만들까요?".into(),
                subject: None,
                asks: None,
            },
            screen: None,
            more: false,
            asker: None,
            in_thread: None,
            device_bot: None,
            lost: None,
        };
        let threads = DeskThreadsSection {
            rows: vec![row(4, "hide")],
            resting: vec![resting(4, "hide"), resting(9, "gone")],
            ..DeskThreadsSection::default()
        };
        let bots = PhoneBots::project(Some(&desk(true, vec![bot("hide", true)])), Some(&threads));
        let rested: Vec<u64> = bots.resting.iter().map(|ask| ask.thread).collect();
        assert_eq!(rested, [4]);
        assert!(bots.asks.is_empty());
        let wire = serde_json::to_string(&bots).unwrap();
        assert!(wire.contains("서명 키를 새로 만들까요?"));
        assert!(!wire.contains("secret-pane"), "{wire}");
    }

    /// A row's line is Hide AI's one line before the reply's words, and a
    /// reply that only started a session has none.
    #[test]
    fn a_row_s_line_is_the_summary_then_the_words_and_none_for_a_session() {
        let mut summed = row(1, "hide");
        summed.summary = Some("한 줄 요약".into());
        summed.last_at_unix_ms = 100;
        summed.last_reply_at_unix_ms = Some(50);
        let mut started = row(2, "hide");
        started.preview = Some(DeskThreadPreview::Job {
            job_id: "secret-job".into(),
        });
        let threads = DeskThreadsSection {
            rows: vec![summed, started],
            ..DeskThreadsSection::default()
        };
        let bots = PhoneBots::project(Some(&desk(true, vec![bot("hide", true)])), Some(&threads));
        assert_eq!(
            bots.row(1).unwrap().line,
            Some(PhoneThreadLine::Text {
                text: "한 줄 요약".into()
            })
        );
        assert_eq!(bots.row(2).unwrap().line, None);
        let with_time = serde_json::to_value(bots.row(1).unwrap()).unwrap();
        assert_eq!(with_time["last_at_unix_ms"], 100);
        assert_eq!(with_time["last_reply_at_unix_ms"], 50);
        let without_time = serde_json::to_value(bots.row(2).unwrap()).unwrap();
        assert!(without_time.get("last_reply_at_unix_ms").is_none());
    }

    /// PRD bot-automation B20: an automation's post names the automation as
    /// its author on the phone, by the name it had when it posted; the
    /// operator's names none.
    #[test]
    fn an_automation_s_post_names_the_automation_on_the_phone() {
        let mut posted = row(1, "hide");
        posted.opener = crate::model::DeskThreadOpener::Automation {
            id: "a1".into(),
            name: "아침 이슈 정리".into(),
            day: "12-04".into(),
            run: None,
        };
        let threads = DeskThreadsSection {
            rows: vec![posted, row(2, "hide")],
            ..DeskThreadsSection::default()
        };
        let bots = PhoneBots::project(Some(&desk(true, vec![bot("hide", true)])), Some(&threads));
        assert_eq!(
            bots.row(1).unwrap().automation.as_deref(),
            Some("아침 이슈 정리")
        );
        assert_eq!(bots.row(2).unwrap().automation, None);
        let wire = serde_json::to_value(bots.row(2).unwrap()).unwrap();
        assert!(wire.get("automation").is_none());
    }

    /// Past the frame's budget the oldest rows go first and are counted,
    /// so the newest threads always reach the phone.
    #[test]
    fn rows_past_the_budget_leave_the_oldest_first() {
        let mut long = row(1, "hide");
        // Three bytes a character: each long row is three fifths of the budget.
        long.title = "가".repeat(LIST_BUDGET / 5);
        let threads = DeskThreadsSection {
            rows: vec![
                long.clone(),
                {
                    let mut next = long.clone();
                    next.number = 2;
                    next
                },
                {
                    let mut next = long;
                    next.number = 3;
                    next
                },
                row(4, "hide"),
            ],
            ..DeskThreadsSection::default()
        };
        let bots = PhoneBots::project(Some(&desk(true, vec![bot("hide", true)])), Some(&threads));
        let numbers: Vec<u64> = bots.rows.iter().map(|row| row.number).collect();
        assert_eq!(numbers, [3, 4]);
        assert_eq!(bots.omitted, 2);
        assert!(wire_len(&bots) <= super::super::FRAME_LIMIT);
    }

    /// Mission-156 review S12: a bot's hotkey conversation, however old its
    /// number, reaches the phone before the list's rows take the budget,
    /// since no list page reads it back.
    #[test]
    fn a_source_conversation_stays_past_the_budget() {
        let mut long = row(2, "hide");
        long.title = "가".repeat(LIST_BUDGET / 5);
        let mut source = row(1, "hide");
        source.source = Some(crate::model::DeskThreadSource::Hotkey);
        let threads = DeskThreadsSection {
            rows: vec![long.clone(), {
                let mut next = long;
                next.number = 3;
                next
            }],
            sources: vec![source],
            ..DeskThreadsSection::default()
        };
        let bots = PhoneBots::project(Some(&desk(true, vec![bot("hide", true)])), Some(&threads));
        let numbers: Vec<u64> = bots.rows.iter().map(|row| row.number).collect();
        assert_eq!(
            numbers,
            [1, 3],
            "the source row stays, the oldest list row goes"
        );
        assert_eq!(
            bots.row(1).and_then(|row| row.source),
            Some(crate::model::DeskThreadSource::Hotkey)
        );
        assert_eq!(bots.bot("hide").unwrap().sources, [1]);
        assert!(wire_len(&bots) <= super::super::FRAME_LIMIT);
    }

    /// Review O8: a bot's many Hide & Peek conversations reach the phone as
    /// the one that moved last, which its 외부 대화 line opens, so they never
    /// push the room's own threads out of the frame, and each one to read.
    #[test]
    fn the_phone_takes_a_bots_newest_hide_and_peek_conversation_and_those_to_read() {
        let hotkey = |number: u64| {
            let mut one = row(number, "hide");
            one.source = Some(crate::model::DeskThreadSource::Hotkey);
            one
        };
        let threads = DeskThreadsSection {
            rows: vec![row(1, "hide")],
            sources: vec![hotkey(9), hotkey(7), hotkey(5)],
            ..DeskThreadsSection::default()
        };
        let project = |threads: &DeskThreadsSection| {
            let desk = desk(true, vec![bot("hide", true)]);
            let bots = PhoneBots::project(Some(&desk), Some(threads));
            assert_eq!(bots.bot("hide").unwrap().sources, [9]);
            bots.rows.iter().map(|row| row.number).collect::<Vec<_>>()
        };
        assert_eq!(project(&threads), [1, 9]);
        // An older one with a reply to read comes too: the bot's dot is lit
        // for it, and its line of 읽을 것 is drawn from its row.
        let reads = vec![5];
        assert_eq!(project(&DeskThreadsSection { reads, ..threads }), [1, 5, 9]);
    }

    /// mission-181: however many questions wait, the frame passes: the oldest
    /// whole, then their first line alone, and the newest left out.
    #[test]
    fn any_number_of_waiting_questions_fits_the_frame_the_oldest_whole() {
        let check = |n: u64| DeskCheck {
            id: format!("desk:{n}:1"),
            thread: Some(n),
            in_thread: None,
            title: format!("Thread {n}"),
            since_unix_ms: n,
            what: DeskCheckKind::Question {
                question: format!("Question {n}?\n{}", "x".repeat(2000)),
                choices: vec!["y".repeat(200); 6],
                item: Some(1),
                writes: true,
                more: false,
            },
            folds: true,
            automation: false,
            asker: None,
            device_bot: None,
            lost: None,
        };
        let mut threads = DeskThreadsSection::default();
        // Two bots whose questions came in turns.
        for (id, odd) in [("hide", 1), ("deploy", 0)] {
            threads.bots.push(DeskBotThreads {
                bot: id.into(),
                checks: (1..=1200).filter(|n| n % 2 == odd).map(check).collect(),
                ..DeskBotThreads::default()
            });
        }
        let bots = PhoneBots::project(
            Some(&desk(true, vec![bot("hide", true), bot("deploy", false)])),
            Some(&threads),
        );
        assert!(wire_len(&bots) <= super::super::FRAME_LIMIT);
        let words = |bot: &str, at: usize| match &bots.bot(bot).unwrap().checks[at].what {
            PhoneCheckKind::Question {
                question, choices, ..
            } => (question.len(), choices.len()),
            other => panic!("{other:?}"),
        };
        for bot in ["hide", "deploy"] {
            assert!(words(bot, 0).0 > 2000 && words(bot, 0).1 == 6, "{bot}");
            let last = bots.bot(bot).unwrap().checks.len() - 1;
            assert_eq!(words(bot, last).1, 0, "{bot}: a later one by its line");
            assert!(
                matches!(
                    &bots.bot(bot).unwrap().checks[last].what,
                    PhoneCheckKind::Question {
                        cut: true,
                        writes: false,
                        ..
                    }
                ),
                "{bot}: and it says so"
            );
            let left = bots.bot(bot).unwrap().checks_more;
            assert_eq!(last + 1 + left, 600, "{bot}: every one is counted");
            assert!(last > 20 && last < 599, "{bot}: {last}");
        }
    }

    /// Review S12: source rows that alone pass the budget leave, newest
    /// kept, and each still opens by the number its bot carries.
    #[test]
    fn source_rows_past_the_budget_still_open_by_their_number() {
        let mut big = row(1, "hide");
        big.source = Some(crate::model::DeskThreadSource::Hotkey);
        // Three bytes a character: each source row is three fifths of the budget, so one fits.
        big.title = "가".repeat(LIST_BUDGET / 5);
        let mut next = big.clone();
        next.number = 2;
        next.bot = "deploy".into();
        let threads = DeskThreadsSection {
            sources: vec![big, next],
            ..DeskThreadsSection::default()
        };
        let bots = PhoneBots::project(
            Some(&desk(true, vec![bot("hide", true), bot("deploy", false)])),
            Some(&threads),
        );
        let numbers: Vec<u64> = bots.rows.iter().map(|row| row.number).collect();
        assert_eq!(numbers, [2]);
        assert_eq!(bots.bot("hide").unwrap().sources, [1]);
        assert!(wire_len(&bots) <= super::super::FRAME_LIMIT);
    }

    /// A conversation's state moves without its revision, so its row rides
    /// with its bot and never among the threads' rows, where a phone before
    /// it would list it; one too large for its share leaves the number and
    /// the revision to read the room by.
    #[test]
    fn a_conversation_s_row_rides_with_its_bot_within_its_share() {
        let project = |title: &str| {
            let mut conversation = row(7, "hide");
            conversation.source = Some(crate::model::DeskThreadSource::Conversation);
            conversation.state = DeskThreadState::Thinking;
            conversation.title = title.into();
            let mut thread = row(8, "hide");
            thread.state = DeskThreadState::Thinking;
            let threads = DeskThreadsSection {
                rows: vec![thread],
                bots: vec![DeskBotThreads {
                    bot: "hide".into(),
                    conversation: Some(conversation),
                    ..DeskBotThreads::default()
                }],
                ..DeskThreadsSection::default()
            };
            PhoneBots::project(Some(&desk(true, vec![bot("hide", true)])), Some(&threads))
        };
        let frame = serde_json::to_value(project("Hide")).unwrap();
        // The one frame tells the conversation's state with the threads'.
        assert_eq!(frame["bots"][0]["conversation"]["row"]["state"], "thinking");
        assert_eq!(frame["rows"][0]["state"], "thinking");
        assert_eq!(frame["rows"].as_array().unwrap().len(), 1);
        assert_eq!(frame["rows"][0]["number"], 8);
        assert!(frame["bots"][0].get("sources").is_none());

        let full = serde_json::to_value(project(&"가".repeat(LIST_BUDGET / 5))).unwrap();
        assert_eq!(
            full["bots"][0]["conversation"],
            serde_json::json!({"number": 7, "rev": 7})
        );
        assert_eq!(full["rows"][0]["number"], 8);
    }

    /// A bot whose rows the budget dropped reads them in its room by `list`,
    /// so its room never opens empty with nothing to press.
    #[test]
    fn a_bot_whose_rows_the_budget_dropped_has_more() {
        let mut long = row(1, "deploy");
        long.title = "가".repeat(LIST_BUDGET / 5);
        let threads = DeskThreadsSection {
            // Three bytes a character: each long row is three fifths of the
            // budget, so the newest long one (hide's) keeps the frame alone.
            rows: vec![
                long.clone(),
                {
                    let mut next = long.clone();
                    next.number = 2;
                    next
                },
                {
                    let mut next = long;
                    next.number = 3;
                    next.bot = "hide".into();
                    next
                },
                row(4, "hide"),
            ],
            ..DeskThreadsSection::default()
        };
        let bots = PhoneBots::project(
            Some(&desk(true, vec![bot("hide", true), bot("deploy", false)])),
            Some(&threads),
        );
        assert!(
            bots.rows.iter().all(|row| row.bot == "hide"),
            "both of its rows left the frame"
        );
        assert!(bots.bot("deploy").unwrap().more);
        assert!(!bots.bot("hide").unwrap().more);
    }

    #[test]
    fn an_approval_ask_names_its_card() {
        let threads = DeskThreadsSection {
            asks: vec![DeskThreadAsk {
                id: "desk:1:3".into(),
                thread: 1,
                bot: "hide".into(),
                title: "t".into(),
                since_unix_ms: 1,
                menu: Default::default(),
                missions: Vec::new(),
                ask: DeskThreadAskKind::Approval {
                    card: DeskCardKind::Command,
                },
                screen: None,
                more: false,
                asker: None,
                in_thread: None,
                device_bot: None,
                lost: None,
            }],
            ..DeskThreadsSection::default()
        };
        let bots = PhoneBots::project(Some(&desk(true, vec![bot("hide", true)])), Some(&threads));
        assert_eq!(
            bots.asks[0].ask,
            PhoneBotAskKind::Approval {
                card: DeskCardKind::Command
            }
        );
    }

    #[test]
    fn a_notice_names_the_bot_that_asks_once() {
        let ask = |id: &str, line: &str, lost| DeskThreadAsk {
            id: id.into(),
            thread: 1,
            bot: "build".into(),
            title: "t".into(),
            since_unix_ms: 1,
            menu: Default::default(),
            missions: Vec::new(),
            ask: DeskThreadAskKind::Bot { line: line.into() },
            screen: None,
            more: false,
            asker: None,
            in_thread: None,
            device_bot: None,
            lost,
        };
        let threads = DeskThreadsSection {
            asks: vec![
                ask("desk:1:3", "Which branch?", None),
                ask(
                    "desk:1:4",
                    "Build: the work stopped partway. Go on?",
                    Some(crate::model::DeskLostWork { at_unix_ms: 1 }),
                ),
            ],
            ..DeskThreadsSection::default()
        };
        let mut build = bot("build", true);
        build.name = "Build".into();
        let bots = PhoneBots::project(Some(&desk(true, vec![build])), Some(&threads));
        let said: Vec<_> = bots
            .asks
            .iter()
            .map(|ask| crate::agent_state::push::bot_row(&bots, ask).notice.detail)
            .collect();
        assert_eq!(
            said,
            [
                Some("Build · Which branch?".to_owned()),
                Some("Build: the work stopped partway. Go on?".to_owned()),
            ]
        );
    }

    /// The page 1.4.3 shipped looks the kind of every row of `agents` up
    /// among the six it was built with as it draws a room's bar
    /// (`providerLabel`, which stops the page on any other), and passes by
    /// a key it does not know. So an agent a definition file adds goes
    /// under a key of its own: what that page reads of the frame's agents
    /// is the catalog's alone, and a kind it only names (a bot's, a
    /// thread's) reaches it as written.
    #[test]
    fn an_added_agent_reaches_the_phone_beside_the_agents_a_shipped_page_reads() {
        /// `DeskAgentId` as the page of 1.4.3 has it (`web/src/snapshot.ts`).
        #[derive(Debug, PartialEq, serde::Deserialize)]
        #[serde(rename_all = "snake_case")]
        enum Shipped {
            Claude,
            Codex,
            Grok,
            Pi,
            Omp,
            Agy,
        }
        #[derive(serde::Deserialize)]
        struct ShippedAgent {
            id: Shipped,
        }
        #[derive(serde::Deserialize)]
        struct ShippedFrame {
            agents: Vec<ShippedAgent>,
        }

        let hermes = AdapterId::parse("hermes").expect("hermes.toml names [acp]");
        let mut on = bot("hide", true);
        on.agent = Some(hermes);
        on.selection.agent = Some(hermes);
        let mut desk = desk(true, vec![on]);
        let claude = desk.agents[0].clone();
        desk.agents.push(DeskAgentSnapshot {
            id: hermes,
            label: "Hermes".into(),
            login_command: "hermes".into(),
            detail: Some("a path of this Mac".into()),
            ..claude
        });
        let mut thread = row(1, "hide");
        thread.agent = Some(hermes);
        let threads = DeskThreadsSection {
            rows: vec![thread],
            ..DeskThreadsSection::default()
        };

        let wire = serde_json::to_value(PhoneBots::project(Some(&desk), Some(&threads))).unwrap();

        let shipped: ShippedFrame = serde_json::from_value(wire.clone()).unwrap();
        let read: Vec<Shipped> = shipped.agents.into_iter().map(|agent| agent.id).collect();
        assert_eq!(read, [Shipped::Claude]);
        assert_eq!(
            wire["added_agents"],
            serde_json::json!([{
                "id": "hermes", "label": "Hermes", "state": "ready", "detail": null,
                "signed_in": true, "login_command": "hermes",
                "models": [{"id": "opus", "label": "Opus 5.5"}],
                "efforts": [{"id": "high", "label": "High"}],
                "profiles": [],
            }])
        );
        assert_eq!(wire["bots"][0]["agent"], "hermes");
        assert_eq!(wire["bots"][0]["selection"]["agent"], "hermes");
        assert_eq!(wire["rows"][0]["agent"], "hermes");

        // With none added the key is absent, as from a Mac before it.
        let plain = PhoneBots::project(Some(&self::desk(true, vec![bot("hide", true)])), None);
        let plain = serde_json::to_value(plain).unwrap();
        assert!(plain.get("added_agents").is_none());
        assert_eq!(plain["agents"][0]["id"], "claude");
    }
}

//! Hide Bot's threads on disk (ADR 0066, PRD hide-bot-threads D-17, D-18):
//! `desk/threads/index.json` holds the next number, the mark of the move
//! from `desk.json`'s one conversation, and one line per thread, which
//! carries every fact a thread's state, counts and unread are read from;
//! `desk/threads/<n>.json` holds a thread's body (its first post, its
//! conversation and its waiting messages), read only while the thread has
//! work or is asked for, and written off the lock by one save thread
//! (`LatestFiles`): a body is a leaf and the index a root, so every body
//! waiting is written before the index, and each removal after the index
//! that dropped its line.
//!
//! The folder is beside `desk.json` and outside it, so an older Hide neither
//! reads nor removes it: a downgrade hides the threads and an upgrade brings
//! them back (B44). The first start of this build moves `desk.json`'s
//! conversation and waiting messages into thread 1, keeping the file as it
//! was once in `desk.json.pre-threads.bak` (owner-only) and marking the move
//! in the index, so a second start, or a start after the process ended
//! between two of the move's writes, moves nothing again (B43).

pub(crate) mod archive;
pub(crate) mod away;
pub(crate) mod in_room;
pub(crate) mod talk;
pub(crate) mod turn;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};

use super::left_rooms::LeftRooms;
use super::{AdapterId, Conversation, NamedSession, Stored};
use crate::agent_state::StopVerdict;
use crate::labels::analysis::LabelEnd;
use crate::latest_file::{Capped, LatestFiles, Tier, keep_first_copy, read_capped, read_within};
use crate::model::{
    DeskAttachment, DeskItem, DeskMention, DeskQueuedMessage, DeskReplyState,
    DeskThreadOpener as ThreadOpener, DeskThreadPreview as ThreadPreview,
};

/// The questions the main conversation keeps waiting at once. At the cap one
/// the operator put away makes room, the oldest first; while none is, a new
/// one is refused (`desk_ask_full`).
pub(crate) const WAITING_ASKS: usize = 16;

const SCHEMA_VERSION: u32 = 1;
// Older readers reject a body with parts before they can save just its tail.
const PAGED_BODY: u32 = 2;
/// The index's cap: a thousand lines of 64 spawned sessions each, with room;
/// the writer never writes past it ([`encode`]).
const INDEX_READ_CAP: u64 = 16 * 1024 * 1024;
/// A body's cap: the conversation's text and lines caps and eight waiting
/// messages, with room for their framing; the writer never writes past it.
const BODY_READ_CAP: u64 = 8 * 1024 * 1024;
/// The threads kept (D-18): past it the oldest with no work left go.
pub(crate) const MAX_THREADS: usize = 1000;
/// The sessions a thread's line remembers (D-28): past it the oldest ended
/// one goes, and one still waiting or holding a place never does.
pub(crate) const MAX_SPAWNED: usize = 64;
/// The projects a thread's line records ([`ThreadLine::record_project`];
/// operator decision 2026-12-04, review round 1 O1). It counts the distinct
/// projects one thread worked in, the unit its use adds (a project worked in
/// again adds nothing). It is [`MAX_SPAWNED`] because an older index kept a
/// project on each of a line's at most 64 sessions, so an older line folds
/// into the record whole ([`ThreadLine::fold_projects`]) and a line's
/// project bytes are no more than those 64 copies were: about 200 bytes an
/// entry with a device-scoped id and a folder's name, at most about 400 with
/// a 255-byte name, so 12 to 25 KiB a full line. That is a bound on a
/// line's entries, not a proof the index fits: the other fields and lines
/// still kept for their work past [`MAX_THREADS`] count too, and
/// [`INDEX_READ_CAP`] stays the writer's last stop ([`encode`]).
/// At the cap, a new project takes the place of the oldest the line
/// records that Hide knows is gone (one of this machine's that the catalog
/// no longer lists; never a device's, whose list may only be away), and
/// when none is, the new one is not recorded; either way the line says its
/// record is no longer whole ([`ThreadLine::projects_cut`]) and the caller
/// writes a diagnostic. A line read with more (written by an uncapped
/// build) keeps every one and takes a new one only in a gone one's place.
pub(crate) const MAX_THREAD_PROJECTS: usize = MAX_SPAWNED;
/// The missions a line records ([`ThreadLine::missions`]): every mission
/// is led by a session the thread started, and the line remembers as many
/// of those.
pub(crate) const MAX_THREAD_MISSIONS: usize = MAX_SPAWNED;
/// The folds a line keeps ([`ThreadLine::folded`]): every question the main
/// conversation can hold, and the few more its sessions and a stop put up.
pub(crate) const FOLDED_ASKS: usize = WAITING_ASKS + 8;
/// The first post's words a line keeps for the list (D-16): past the six
/// lines its row shows before `더 보기` in any script (operator 2026-12-03),
/// the thread itself holding the whole post.
pub(crate) const LINE_TEXT_BYTES: usize = 1024;
/// The first line of the last reply a line keeps as its preview (B7).
pub(crate) const PREVIEW_CHARS: usize = 200;
/// The first post's files a line keeps for its row (D-31): the row draws
/// these and counts the rest from `files`.
pub(crate) const ROW_ATTACHMENTS: usize = 3;

fn file_count(files: &[DeskAttachment]) -> u32 {
    u32::try_from(files.len()).unwrap_or(u32::MAX)
}

fn row_attachments(files: &[DeskAttachment]) -> Vec<DeskAttachment> {
    files.iter().take(ROW_ATTACHMENTS).cloned().collect()
}
/// The title of the thread `desk.json`'s one conversation becomes (D-17).
pub(crate) const EARLIER_TITLE: &str = "이전 대화";

/// A session the thread started (D-28): its spawn's intent, kept on the
/// line so a tab past the ledger's marks still opens, with the session's
/// lasting facts once its pane was seen.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadSpawned {
    pub intent: String,
    pub at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<NamedSession>,
    /// Where an index an older Hide wrote kept the registered project the
    /// session started in (PRD Hide Bot 2 D-14), read once into the line's
    /// [`ThreadLine::projects`] at the start ([`ThreadLine::fold_projects`])
    /// and never written again.
    #[serde(default, skip_serializing)]
    pub project: Option<ThreadProject>,
}

/// A registered project a thread worked in, by the catalog's id and the
/// name it had when it was recorded.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadProject {
    pub id: String,
    pub label: String,
}

/// The operator's answers to missions a thread records that its
/// conversation does not draw yet, its body being away, at most: past it
/// the oldest goes, logged (engineering #15). A body read draws them.
pub(crate) const ANSWERS_TO_DRAW: usize = 16;

/// The operator's answer to a mission a thread records, as its conversation
/// keeps it (`DeskItem::MissionAnswer`), waiting on the thread's line while
/// its body is away; a read that brings the body in draws it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct MissionAnswerToDraw {
    pub mission: String,
    pub question: String,
    pub answer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<u8>,
    pub key: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    pub at_ms: u64,
}

impl MissionAnswerToDraw {
    /// The conversation's item for it, under `id`.
    pub(crate) fn item(self, id: u64) -> DeskItem {
        DeskItem::MissionAnswer {
            id,
            mission: self.mission,
            question: self.question,
            answer: self.answer,
            option: self.option,
            key: self.key,
            node: self.node,
            at_ms: self.at_ms,
        }
    }
}

/// What recording a project did to a line ([`ThreadLine::record_project`]).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Recorded {
    /// It is new to the line.
    Added,
    /// The line records it already.
    Already,
    /// The line was full: `dropped`, the oldest project it recorded that
    /// Hide knows is gone, made room for it.
    Replaced { dropped: ThreadProject },
    /// The line was full of projects not known to be gone: it is not
    /// recorded. `first` when the line's record was whole until now.
    Full { first: bool },
}

impl Recorded {
    /// Whether the line changed, so it is saved and its row moves.
    pub(crate) fn moved(&self) -> bool {
        match self {
            Self::Added | Self::Replaced { .. } => true,
            Self::Already => false,
            Self::Full { first } => *first,
        }
    }
}

/// Hide AI's read of the thread's last reply (D-11, D-29, D-30): the reply
/// it is about, its one line, which the row shows as the reply's summary,
/// how it ended, and whether it still asks the operator its question. Once
/// another turn starts the question stands among the thread's
/// ([`ThreadLine::standing`]), unless the operator's own words began that turn;
/// the line stays the reply's summary until a newer reply. A file written
/// before the line was kept for every reply held only questions, so a verdict
/// without `question` is one.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadVerdict {
    pub reply: u64,
    pub line: String,
    #[serde(default = "asked")]
    pub question: bool,
    /// How the label read the end of the turn, as a session's is read
    /// (`RowFacts::end`); none in a file written before it was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<LabelEnd>,
    /// The questions it asks as the session record keeps them, by its ids
    /// (`links::ledger::missed_id`); none where the record keeps none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<String>,
}

/// What a thread's line holds read, taken before a read moves it
/// ([`ThreadLine::unread_to`]).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ReadState {
    /// The last item there was to read.
    newest: Option<u64>,
    seen: u64,
    bot_told: u64,
    ended_missions: Vec<String>,
}

/// A question Hide AI read in a reply of the thread that a turn went by over:
/// it waits as a session's does (`docs/status-model/questions.md`, A question
/// still waiting), until the operator answers it or puts it away, or its bot
/// or Hide AI settles it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct StandingQuestion {
    pub reply: u64,
    pub line: String,
    pub at_ms: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<String>,
}

/// The most of them one thread keeps; past it the oldest goes.
const STANDING_QUESTIONS: usize = 16;

fn asked() -> bool {
    true
}

/// A reply and the question card that asks what it asks, each by its item.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReplyCard {
    pub reply: u64,
    pub card: u64,
}

/// A guest's reply, by its item in the guest's own seat line and in the
/// thread it takes part in, where it was copied.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReplyCopy {
    pub reply: u64,
    pub item: u64,
}

/// Why a thread stopped, until `다시 시작` or its next turn (D-11).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ThreadStopped {
    /// Its process died, or a cap ended it, under the thread.
    Process,
    /// The agent refused the thread's message for its sign-in.
    SignIn,
    /// Its turn failed and the operator has not tried again.
    Failed,
}

/// The bot automation run a thread works for (ADR 0070, A run's turn): the
/// run whose message last began a turn there. Every turn after it, until the
/// next run's message begins one, is that run's too: the agent's own, a
/// session's end and the operator's answer go on with the run's conversation.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadRun {
    /// The automation whose run it is, since several can wake one thread.
    pub automation: String,
    /// The run's message in the thread, by which its book names it too
    /// (`automations::RunPost::item`).
    pub item: u64,
    /// How its last turn that ended did; none before one has. Whether one is
    /// under way is the line's to say ([`turn::ThreadTurn`]), and both are
    /// read together ([`ThreadLine::run_end`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<RunTurnEnd>,
}

/// How a turn of a bot automation's run ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RunTurnEnd {
    Done,
    /// The operator stopped it with ■.
    Stopped,
    /// It failed, or its process ended under it.
    Failed,
}

/// What ■ took back that the agent still remembers.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct TookBack {
    /// The agent's session that holds the messages.
    pub session: String,
    /// How each begins, oldest first, which says which one is meant.
    pub words: Vec<String>,
}

/// One thread in the index: every fact its state, counts, unread and row are
/// read from, so no rule needs its body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadLine {
    pub number: u64,
    /// The bot whose room it is in (PRD Hide Bot 2 D-06); none is the
    /// default bot, so every line from before many bots is its (B30).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<String>,
    /// The window's key for the post that made it, so the post sent again,
    /// before or after a restart, answers this thread (B52).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<String>,
    #[serde(default)]
    pub opener: ThreadOpener,
    /// The place it is its bot's source conversation of (mission-156, E2):
    /// every message from there joins it, it stays off the room's center
    /// list and no sweep takes it, being at most one per bot and source.
    /// None for an ordinary thread and for every line an older Hide wrote,
    /// which reads past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<crate::model::DeskThreadSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continued: Option<(String, u64)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<crate::model::DeskThreadOrigin>,
    /// The conversation is owed what the thread does next: for work
    /// requested there, its next finished reply, and the one after it while
    /// that work asks what the operator has not answered; and for what they
    /// answered there (`Runtime::desk_result_follows`). Old posts and what
    /// the operator says in the thread never acquire this.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reporting: bool,
    /// Its bot was called with `@` from the room's conversation, and answers
    /// there ([`in_room::InRoom`]). None on every other thread, one from
    /// before it included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_room: Option<in_room::InRoom>,
    /// Kept beside the origin, even when an older host rewrites the post.
    #[serde(skip)]
    pub head_is_start: bool,
    #[serde(skip)]
    pub moving: bool,
    /// The messages ■ took back to its box that the agent's session holds:
    /// the next one that goes there says so (`desk_with_taken_back`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub took_back: Option<TookBack>,
    /// The person's newest messages that picked bots with `@`, waiting ones
    /// and the one at work: ■ leaves such a message in the thread, since a
    /// box given its words alone would send them to no bot it named.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub named: Vec<u64>,
    /// The first post's item id, which its body's head holds too: the index
    /// keeps its copy so a post sent again with its `intent` answers the
    /// same item with no body read in (PRD external-connections B10). None
    /// for a line written before it was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_item: Option<u64>,
    pub at_ms: u64,
    pub last_at_ms: u64,
    /// When the operator last wrote in it themselves, which a message
    /// written by a program, a bot or an automation never moves; a post
    /// placed in the room (⌘↵) is its thread's, not the conversation's.
    /// Read through [`ThreadLine::operator_at`], since a line kept before
    /// it holds none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator_at_ms: Option<u64>,
    /// The agent the thread runs to its end (D-10); none only for thread 1
    /// moved from a `desk.json` that named none, until its first reply, and
    /// for a line that named a text that is no kind at all ([`kind_or_none`]).
    #[serde(deserialize_with = "kind_or_none")]
    pub agent: Option<AdapterId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The agent's profile its session opens in, by id (mission-132): the
    /// one its post took, changed only from its box; none for the built-in
    /// one, as every thread before profiles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// That profile's name when it was picked, so a profile the machine no
    /// longer lists is still named by it, never by its id (mission-132).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_name: Option<String>,
    /// A hotkey conversation's own choice in its small window's bar: the
    /// agent, profile, model and effort its messages carry from then on
    /// (`DeskHotkeyAsk::pick`), which it moves to at the turn of the first
    /// message sent with it; none until one is chosen, and on every other
    /// thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<crate::model::DeskSelection>,
    /// Another agent the operator chose for the thread, its profile, model
    /// and effort beside it, that its next turn opens (mission-163 switch):
    /// `agent`, `model`, `profile`, `session` and `stopped` stay the old
    /// agent's until that session opened, so an open that fails leaves the
    /// thread where it was ([`ThreadLine::runs_next`]). Kept across a
    /// restart; an older Hide reads past it and stays on the old agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switch: Option<crate::model::DeskSelection>,
    /// The room's new topic asked for while a turn ran (`새 주제로 시작`):
    /// its divider is placed once the turn ended, after its reply and
    /// before the messages waiting behind it (mission-163). An older Hide
    /// reads past it and places none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub topic_due: bool,
    /// The thread's ACP session, told Hide Bot's guide, loaded again on its
    /// next start (D-08).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The instructions `session` was told, by their digest
    /// (`hide_desk::instructions_digest`): a session loaded again under
    /// another is told the current ones once. None for a session kept before
    /// the digest was, which was told older instructions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide: Option<String>,
    /// The first post, cut at [`LINE_TEXT_BYTES`] on a character.
    pub text: String,
    #[serde(default)]
    pub text_cut: bool,
    #[serde(default)]
    pub files: u32,
    /// The first post's first [`ROW_ATTACHMENTS`] files, for its row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<DeskAttachment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<ThreadPreview>,
    /// The operator's messages after the first and Hide Bot's replies.
    #[serde(default)]
    pub replies: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spawned: Vec<ThreadSpawned>,
    /// The registered projects the thread worked in, each once, in the order
    /// they were recorded (operator decision 2026-12-04): its bot's working
    /// project when it was posted, a project a session it started went to,
    /// a project whose checkout holds a file its bot opened. A project is
    /// taken off neither by a change of the bot's settings nor by its
    /// removal from Hide, so the record outlives the catalog, until the
    /// line holds [`MAX_THREAD_PROJECTS`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<ThreadProject>,
    /// The record lost a project at [`MAX_THREAD_PROJECTS`], a gone one
    /// dropped or a new one left out, so `projects` is not every project the
    /// thread worked in. It stays once set.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub projects_cut: bool,
    /// The missions a session the thread started conducted, by id, each
    /// once, oldest first (with-hide/hide#3802): the thread keeps them when
    /// their Conductor's pane closes, another session takes the mission
    /// over or Hide starts again, so its head chip, its question and its
    /// completion card stay the thread's. Past [`MAX_THREAD_MISSIONS`] the
    /// oldest finished one goes ([`ThreadLine::record_mission`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missions: Vec<String>,
    /// The operator's answers to its missions its conversation does not
    /// draw yet, its body being away when they came, oldest first, at most
    /// [`ANSWERS_TO_DRAW`] (mission-149). An index an older Hide wrote kept
    /// each mission's last answer here as `mission_answers`, which is read
    /// past: those cannot be placed in the conversation's time order, and
    /// the mission's own history keeps every answer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers_to_draw: Vec<MissionAnswerToDraw>,
    /// The missions it records that closed (done, waiting for their merges,
    /// or cancelled) since a window last showed the thread, oldest first
    /// (operator decision 2026-12-11, mission-147): while any is here the
    /// thread is a line to read, as a reply no window has read is, until a
    /// window shows their end cards ([`ThreadLine::note_mission_ended`],
    /// [`ThreadLine::read_mission_ends`]). Saved with the index, so it
    /// outlives a restart; at most the missions the line records.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ended_missions: Vec<String>,
    /// Hide Bot's last reply, by its item id in the thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_reply: Option<u64>,
    /// The last reply that answers the operator (`DeskItem::Reply::wake` is
    /// false), kept only while it is not the last reply itself; zero when
    /// none does. The name it is saved by is the one it had when only a
    /// mission's wakes were told apart.
    #[serde(
        default,
        rename = "last_reply_to_read",
        skip_serializing_if = "Option::is_none"
    )]
    pub last_answer: Option<u64>,
    /// The last answer Hide AI read as finished, kept through the turns and
    /// answers that come after it.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub finished_answer: u64,
    /// A guest's seat line's last reply as it stands in its thread, which how
    /// Hide AI read it is laid on too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied: Option<ReplyCopy>,
    /// The last item put to the operator to read whatever a turn says: the
    /// reply they marked unread, or the notice of a failure that may have no
    /// reply ([`Self::mark_for_reading`]). Unread while it is past `seen`.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub marked: u64,
    /// The same reply's time, when known in the persisted index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_reply_at_ms: Option<u64>,
    /// The same reply ended cut short (`DeskReplyState::Stopped`): the
    /// operator stopped it, its process ended under it or it failed. Not
    /// read, it is a stop nobody judged finished, the plain dot rather than a
    /// finished turn's green, as a session's is, over a session it started at
    /// work too (`thread_mark`, with-hide/hide#3821). False for a line kept
    /// before it was, which drew every reply as finished.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub last_reply_cut: bool,
    /// The item the operator read the replies through (D-16).
    #[serde(default)]
    pub seen: u64,
    /// The last reply a bot automation's run ended its turn with (round-3
    /// decision 21): the main bot tells what a run found, so that reply is
    /// no line to read; the operator never read it, so a question Hide AI
    /// reads in it still stands in 내 차례 (`question_read` reads `seen`).
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub run_read: u64,
    /// The last reply that is read (`seen`) only because its bot told it in
    /// the main conversation: the operator has not opened the thread since,
    /// so a question Hide AI reads in it still stands over the main box
    /// ([`Self::operator_read`]). An older Hide reads past it.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub bot_told: u64,
    /// The bot automation run it works for ([`ThreadRun`]): the one record
    /// of which run a turn is, which the run's report, its end and what its
    /// main bot is told are read from. None where no run began a turn, and
    /// an older Hide reads past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<ThreadRun>,
    /// The turn under way in its seat, or the one an end of Hide cut that
    /// the person has not decided on. An older Hide reads past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<turn::ThreadTurn>,
    /// The first of the messages its agent may never have got, since an end
    /// of Hide cut their turns before the prompt went, until a prompt does
    /// (`Runtime::desk_with_unheard`). An older Hide reads past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unheard: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<ThreadVerdict>,
    /// The questions of earlier replies that still wait, oldest first
    /// ([`Self::prose_questions`]). An older Hide reads past them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub standing: Vec<StandingQuestion>,
    /// The reply its bot told in the main conversation, and the card there
    /// that asks what it asks: Hide AI's read of that reply is no question
    /// of the thread's, before the card is answered and after. A later reply
    /// asks for itself. An older Hide reads past it and shows both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relayed: Option<ReplyCard>,
    /// Hide AI's short title of the thread, its conversation's goal, renamed
    /// as a session's when its flow changes (PRD bot-thread-analysis D-05);
    /// none before its first analysis, and for a line an older Hide wrote,
    /// which reads past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_title: Option<String>,
    /// Since when the thread waits for a seat (the seat line, D-09).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_since_ms: Option<u64>,
    /// How many of its messages wait.
    #[serde(default)]
    pub queued: u32,
    /// How many of them go ahead of its stopped line, alone
    /// (`DeskQueuedMessage::once`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub once: u32,
    /// Its waiting messages are stopped with ■ (PRD desk-queue D-10).
    #[serde(default)]
    pub paused: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped: Option<ThreadStopped>,
    /// The usage limit its last failed turn ran into, read through
    /// [`ThreadLine::stopped_limit`]. An older Hide reads past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<crate::model::DeskLimit>,
    /// What its bots last said, the reply's item and how much it says, and
    /// every approval that waits ([`Self::stand`]); none in an index from
    /// before it until the body is read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    /// Its agent's question to the operator still waiting (`hide thread
    /// ask`, PRD Hide Bot 2 B18), the whole card, kept on the line so Needs
    /// You reads it without the body and it lasts across restarts. It is the
    /// one record that a question was asked: `hide thread ask` answers its
    /// agent only once the index holding it is on disk, and the body's
    /// [`ThreadBody::settled_ask`] says whether it was answered since, so a
    /// body read settles the two ([`ThreadLine::settle_ask`]) however a stop
    /// fell between their writes. Of the main conversation's several, the
    /// newest; every reader goes through [`ThreadLine::waiting_asks`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<ThreadAsk>,
    /// The main conversation's questions asked before `ask` that still wait
    /// too, the oldest first; empty in a work thread, which holds one. With
    /// `ask` at most [`WAITING_ASKS`]. An older Hide reads past them and
    /// closes their cards when it reads the body.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub earlier_asks: Vec<ThreadAsk>,
    /// The questions of its line the operator folded with `×` (무시하기),
    /// by the item its 내 차례 line is named after (`DeskThreadAsk::id`):
    /// its agent's card's or the reply Hide AI read as one, an item id, or
    /// a session's ask's `since_ms`, the name that ask's line has. Newest
    /// last, at most [`FOLDED_ASKS`]: a folded question leaves
    /// 내 차례, 쉬는 중, its thread's `확인할 것` and its agent's list, as a
    /// session's folded question does, and `되돌리기` opens it again. A new
    /// question is a new item, so a fold never hides one asked after it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folded: Vec<u64>,
    /// The record of the ends of its sessions it was told
    /// (`runtime::child_ends`), written in the pass that sees one.
    #[serde(default, skip_serializing_if = "ThreadEnds::is_empty")]
    pub ends: ThreadEnds,
    /// The bot that leads it when it is not its room's bot (PRD
    /// bot-to-bot-talk 3, 이끄는 봇): a person's `@` in the room, or the room's
    /// bot calling another, made it. Its seat is this line's own and runs as
    /// that bot ([`ThreadLine::seat_bot`]); `bot` stays the room's. None for
    /// a thread its room's bot leads, every line an older Hide wrote
    /// included, which reads past it as its room bot's thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
    /// The first of its guests, whose seats run on lines of their own (PRD
    /// 3, 손님 봇), where an older Hide reads the one it knows of. All of
    /// them are read through [`Self::guests`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<talk::ThreadGuest>,
    /// The guests after the first. An older Hide reads past them, and what
    /// they said stands in the thread under their names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more_guests: Vec<talk::ThreadGuest>,
    /// On a guest's own line: the thread it takes part in, where its
    /// replies are placed. Such a line is on no list (PRD 3, scene 4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<u64>,
    /// Its talk between bots, with the count left (PRD 4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub talk: Option<talk::ThreadTalk>,
    /// The bots of other devices that take or took part in it, `lead` and
    /// `guest` naming each by its id (PRD bot-other-device, ADR 0072).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub away: Vec<away::AwayBot>,
    /// On a hidden seat's line that works for a thread of another device:
    /// whose it is, and how each message it was handed ended. Its `host` is
    /// [`away::ELSEWHERE`], so it stands on no list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<away::AskedSeat>,
}

/// The ends a thread's record keeps unread that its conversation draws
/// already, at most: past it, one superseded by a newer end of the same
/// session goes before the oldest, logged (engineering #15). Each session
/// keeps its latest undrawn end until the body is read in to draw it. The
/// drawn record fills only while
/// the thread's agent cannot take a turn, since a waiting end wakes it.
pub(crate) const UNREAD_ENDS: usize = 16;

/// A delegated session's end its parent is told (`runtime::child_ends`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ChildEnd {
    /// The child's registration.
    pub agent_id: String,
    /// Its pane, as the core names it (a device's with its address).
    pub pane_id: String,
    pub name: String,
    pub end: crate::model::SessionEnd,
    /// The core's turn number: with the registration, which end this is;
    /// for a pane parent, its cell's revision.
    pub turn: u64,
    /// When it ended, as far as Hide knows.
    pub at_ms: u64,
    /// On a thread's record: its conversation does not draw it yet, its body
    /// being away. A read that brings the body in draws it, unless the
    /// conversation holds it already (a stop between the body's write and
    /// the index's).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub to_draw: bool,
}

/// The ends of its sessions a thread was told (`runtime::child_ends`), on
/// its index line, which is always in memory and saved on every change: the
/// one record, apart from its conversation, which lets its oldest items go
/// (`desk::MAX_ITEMS`), so a restart neither writes one twice nor loses one
/// unread, and a session's next end cannot take the place of one the thread
/// has not stored.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadEnds {
    /// The newest turn of each session, by registration, whose end the
    /// thread holds: an end of that turn or an earlier one is not written
    /// again. A registration the ledger no longer has is let go.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub told: BTreeMap<String, u64>,
    /// The ends no turn of its agent read yet, oldest first, each marked
    /// while its conversation does not draw it; a turn that read them and
    /// ended done lets them go. A turn runs with its body in, which draws
    /// first, so an end not drawn is always unread too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread: Vec<ChildEnd>,
}

impl ThreadEnds {
    pub(crate) fn is_empty(&self) -> bool {
        self.told.is_empty() && self.unread.is_empty()
    }

    /// Whether an end waits for its conversation to draw it.
    pub(crate) fn to_draw(&self) -> bool {
        self.unread.iter().any(|end| end.to_draw)
    }

    /// Whether the end of `agent`'s turn `turn` is held already.
    pub(crate) fn holds(&self, agent: &str, turn: u64) -> bool {
        self.told.get(agent).is_some_and(|told| *told >= turn)
    }
}

/// A waiting question of the thread's agent, as its card holds it: the
/// card's item, when it was asked, the question, the answers offered and
/// the session it is about, so the card can be made again from the line
/// alone.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadAsk {
    pub item: u64,
    pub at_ms: u64,
    pub question: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<crate::model::DeskAskSession>,
    /// The screen request it asks for (`DeskItem::Ask::screen`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    /// The desktop host instance holding that request, as `hided` marks a
    /// registered host (its process id and start); the question waits only
    /// while that instance runs (review S7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen_host: Option<String>,
    /// The automation whose call this is (불러 주기, round-3): its two
    /// answers are Hide's own, which wake no agent. An older Hide reads past
    /// it and sends an answer to the thread's agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
    /// The bot that asked when it is not the thread's lead: its guest, or
    /// the room's bot on a talk's last turn (PRD bot-to-bot-talk 4), which
    /// the answer goes back to. An older Hide reads past it and sends an
    /// answer to the thread's agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// Hide asks it about the work of `by`, a bot of another device, that
    /// went when its device stopped (`DeskItem::Ask::lost`): its two answers
    /// are Hide's own. An older Hide reads past it and sends an answer to
    /// the thread's agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lost: Option<crate::model::DeskLostWork>,
    /// The automation whose run the thread worked for ([`ThreadRun`]) as its
    /// agent asked ([`ThreadLine::hold_ask`]); none before any run, and for a
    /// question of Hide's own. An older Hide reads past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation: Option<String>,
}

/// A first line's length, in characters.
const FIRST_LINE_CHARS: usize = 200;

impl ThreadAsk {
    /// The line's record of question card `card`; none for any other item.
    pub(crate) fn of(card: &DeskItem) -> Option<Self> {
        match card {
            DeskItem::Ask {
                id,
                question,
                choices,
                session,
                at_ms,
                screen,
                bot,
                lost,
                ..
            } => Some(Self {
                item: *id,
                at_ms: *at_ms,
                question: question.clone(),
                choices: choices.clone(),
                session: session.clone(),
                screen: screen.clone(),
                screen_host: None,
                call: None,
                by: bot.clone(),
                lost: *lost,
                automation: None,
            }),
            _ => None,
        }
    }

    /// Its question's first line, for Needs You and the agent's answer.
    pub(crate) fn line(&self) -> String {
        first_line(&self.question)
    }

    /// The pane of the session it is about.
    pub(crate) fn pane(&self) -> Option<&str> {
        self.session
            .as_ref()
            .map(|session| session.pane_id.as_str())
    }

    /// Its card, waiting.
    fn card(&self) -> DeskItem {
        DeskItem::Ask {
            id: self.item,
            question: self.question.clone(),
            choices: self.choices.clone(),
            session: self.session.clone(),
            at_ms: self.at_ms,
            answer: None,
            replaced: false,
            screen: self.screen.clone(),
            bot: self.by.clone(),
            lost: self.lost,
            // The words of its turn went with the card this one replaces.
            no_result: false,
        }
    }
}

/// A post's own words after the quote a window put ahead of them, the
/// whole text for a post that starts with none: `답하기` and
/// `인용해 말하기` send `> [<head>](#item-<id>)` (or
/// `#thread-<n>-item-<id>`), `> <line>` and an empty line before the words,
/// as `quotedText` in `web/src/deskQuote.ts` writes them.
/// The most characters a post's title keeps.
pub(crate) const POST_TITLE_CHARS: usize = 120;

/// A post's title (PRD Hide Bot D-05, D-14): the first line of its own
/// words `text`, after a quote it starts with (`인용해 말하기`), with no
/// control characters, cut at [`POST_TITLE_CHARS`]; an automation's post is
/// titled by its name, and a post of one run's own thread from before one
/// thread per automation by its name and day (PRD bot-automation D-16;
/// ADR 0070), its body being the task as written. A thread's title until
/// Hide AI names it, and the words a room's list draws for the post (PRD
/// bot-thread-analysis B3, B5).
pub(crate) fn post_title(opener: &crate::model::DeskThreadOpener, text: &str) -> String {
    if let crate::model::DeskThreadOpener::Automation { name, day, .. } = opener {
        let title = if day.is_empty() {
            name.clone()
        } else {
            format!("{name} · {day}")
        };
        return title.chars().take(POST_TITLE_CHARS).collect();
    }
    quote_words(text)
        .lines()
        .map(str::trim)
        .find(|text| !text.is_empty())
        .unwrap_or_default()
        .chars()
        .filter(|character| !character.is_control())
        .take(POST_TITLE_CHARS)
        .collect()
}

pub(crate) fn quote_words(text: &str) -> &str {
    let mut lines = text.splitn(3, '\n');
    let (Some(head), Some(line), Some(rest)) = (lines.next(), lines.next(), lines.next()) else {
        return text;
    };
    let linked = head.starts_with("> [") && head.ends_with(')') && head.contains("](#");
    match rest.strip_prefix('\n') {
        Some(words) if linked && line.starts_with("> ") => words,
        _ => text,
    }
}

/// The first line of `text` with words, on one line, at most
/// [`FIRST_LINE_CHARS`]: a question's for Needs You, a letter's for its
/// conversation line.
pub(crate) fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .chars()
        .filter(|character| !character.is_control())
        .take(FIRST_LINE_CHARS)
        .collect()
}

impl ThreadLine {
    pub(crate) fn is_conversation(&self) -> bool {
        self.source == Some(crate::model::DeskThreadSource::Conversation)
    }

    pub(crate) fn lasting(&self) -> bool {
        matches!(
            self.source,
            Some(
                crate::model::DeskThreadSource::Conversation
                    | crate::model::DeskThreadSource::Hotkey
            )
        )
    }

    /// When the operator last wrote in it themselves. A thread they opened
    /// before that was kept answers with when it last moved, the nearest
    /// time its line holds; a conversation's is read from its body as the
    /// threads are restored (`rooms::restore`).
    pub(crate) fn operator_at(&self) -> Option<u64> {
        self.operator_at_ms.or_else(|| {
            (!self.is_conversation() && self.opener.is_plain_operator()).then_some(self.last_at_ms)
        })
    }

    /// A thread's line as it is posted: its first post cut at
    /// [`LINE_TEXT_BYTES`] on a character, its files counted and the first
    /// [`ROW_ATTACHMENTS`] kept, and nothing else yet.
    pub(crate) fn new(
        at_ms: u64,
        agent: Option<AdapterId>,
        text: &str,
        files: &[DeskAttachment],
    ) -> Self {
        let mut end = text.len().min(LINE_TEXT_BYTES);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        Self {
            number: 0,
            bot: None,
            intent: None,
            opener: ThreadOpener::default(),
            source: None,
            continued: None,
            origin: None,
            reporting: false,
            in_room: None,
            head_is_start: false,
            moving: false,
            took_back: None,
            named: Vec::new(),
            head_item: None,
            at_ms,
            last_at_ms: at_ms,
            operator_at_ms: None,
            agent,
            model: None,
            effort: None,
            profile: None,
            profile_name: None,
            next: None,
            switch: None,
            topic_due: false,
            session: None,
            guide: None,
            text: text[..end].to_owned(),
            text_cut: end < text.len(),
            files: file_count(files),
            attachments: row_attachments(files),
            preview: None,
            replies: 0,
            spawned: Vec::new(),
            projects: Vec::new(),
            projects_cut: false,
            missions: Vec::new(),
            answers_to_draw: Vec::new(),
            ended_missions: Vec::new(),
            last_reply: None,
            last_answer: None,
            finished_answer: 0,
            copied: None,
            marked: 0,
            last_reply_at_ms: None,
            last_reply_cut: false,
            said: None,
            seen: 0,
            run_read: 0,
            bot_told: 0,
            run: None,
            turn: None,
            unheard: None,
            verdict: None,
            standing: Vec::new(),
            relayed: None,
            ai_title: None,
            line_since_ms: None,
            queued: 0,
            once: 0,
            paused: false,
            stopped: None,
            limit: None,
            ask: None,
            earlier_asks: Vec::new(),
            folded: Vec::new(),
            ends: ThreadEnds::default(),
            lead: None,
            guest: None,
            more_guests: Vec::new(),
            host: None,
            talk: None,
            away: Vec::new(),
            asked: None,
        }
    }

    /// The bot its seat runs as: its lead, else its room's bot; none is the
    /// default bot (PRD bot-to-bot-talk 4).
    pub(crate) fn seat_bot(&self) -> Option<&str> {
        self.lead.as_deref().or(self.bot.as_deref())
    }

    /// The bots a person's `@` or its lead's call brought in, in the order
    /// they came, at most [`talk::GUESTS_MAX`].
    pub(crate) fn guests(&self) -> impl Iterator<Item = &talk::ThreadGuest> {
        self.guest.iter().chain(&self.more_guests)
    }

    /// Its guest `bot`.
    pub(crate) fn guest_of(&self, bot: &str) -> Option<&talk::ThreadGuest> {
        self.guests().find(|guest| guest.bot == bot)
    }

    pub(crate) fn guest_of_mut(&mut self, bot: &str) -> Option<&mut talk::ThreadGuest> {
        self.guest
            .iter_mut()
            .chain(&mut self.more_guests)
            .find(|guest| guest.bot == bot)
    }

    /// Bot `guest` takes part from now.
    pub(crate) fn add_guest(&mut self, guest: talk::ThreadGuest) {
        match self.guest {
            None => self.guest = Some(guest),
            Some(_) => self.more_guests.push(guest),
        }
    }

    /// Guest `bot` takes part no more.
    pub(crate) fn take_guest(&mut self, bot: &str) -> Option<talk::ThreadGuest> {
        let first = self.guest.take_if(|guest| guest.bot == bot);
        if first.is_some() {
            if !self.more_guests.is_empty() {
                self.guest = Some(self.more_guests.remove(0));
            }
            return first;
        }
        let at = self.more_guests.iter().position(|guest| guest.bot == bot)?;
        Some(self.more_guests.remove(at))
    }

    /// The bots that take part: its lead, the room's bot that called it and
    /// its guests.
    pub(crate) fn bots_in(&self) -> usize {
        1 + usize::from(self.caller().is_some()) + self.guests().count()
    }

    /// Whether it is a guest's seat in another thread, on no list.
    pub(crate) fn is_guest_seat(&self) -> bool {
        self.host.is_some()
    }

    /// The thread of this machine a guest's seat takes part in; none for a
    /// hidden seat that works for another device's thread.
    pub(crate) fn host_here(&self) -> Option<u64> {
        self.host.filter(|host| *host != away::ELSEWHERE)
    }

    /// The bot of another device `id` names, while it takes part.
    pub(crate) fn away_seat(&self, id: &str) -> Option<&away::AwaySeat> {
        self.away.iter().find(|bot| bot.id == id)?.seat.as_ref()
    }

    pub(crate) fn away_seat_mut(&mut self, id: &str) -> Option<&mut away::AwaySeat> {
        self.away.iter_mut().find(|bot| bot.id == id)?.seat.as_mut()
    }

    /// Whether one more message fits what waits for bot `id` of another
    /// device: asked before anything is placed, so a refused message stands
    /// nowhere. Any other bot has its own line.
    pub(crate) fn away_room(&self, id: &str) -> Result<(), &'static str> {
        match self.away_seat(id) {
            Some(seat) if seat.said.len() >= away::AWAY_SAID_MAX => Err("desk_queued_full"),
            _ => Ok(()),
        }
    }

    /// Whether it stands on the lists a person reads (PRD bot-to-bot-talk,
    /// scene 4): every thread but a guest's seat, which its host thread
    /// stands for. The one predicate every list, count, unread, 내 차례
    /// line, `@` menu, phone page and the sweep read.
    pub(crate) fn listed(&self) -> bool {
        !self.is_guest_seat()
    }

    /// The room's bot that called its lead from its conversation and takes
    /// part from there (PRD 3, 화면 3): a thread another bot leads, opened by
    /// its room's bot from the conversation.
    pub(crate) fn caller(&self) -> Option<&str> {
        let origin = self.origin.as_ref()?;
        (self.lead.is_some()
            && origin.opened_by == crate::model::DeskThreadOpenedBy::Bot
            && origin.asked_in == crate::model::DeskThreadAskedIn::Conversation)
            .then(|| {
                self.bot
                    .as_deref()
                    .unwrap_or(crate::desk::bots::DEFAULT_BOT)
            })
    }

    /// Whether the operator folded the question named after `item`.
    pub(crate) fn folds(&self, item: u64) -> bool {
        self.folded.contains(&item)
    }

    /// Folds the question named after `item` (`open` false), or opens it
    /// again; whether the record changed. At [`FOLDED_ASKS`] the oldest
    /// fold whose question no longer `stands` (answered, replaced or gone)
    /// makes room; while every one still stands, the oldest goes and its
    /// question comes back open where the operator sees it, to fold again,
    /// since a refusal would reach only the log while the tray shows the
    /// fold. Either is logged.
    pub(crate) fn fold(&mut self, item: u64, open: bool, stands: impl Fn(u64) -> bool) -> bool {
        let at = self.folded.iter().position(|folded| *folded == item);
        match (at, open) {
            (Some(at), true) => {
                self.folded.remove(at);
                true
            }
            (None, false) => {
                if self.folded.len() >= FOLDED_ASKS {
                    let finished = self.folded.iter().position(|folded| !stands(*folded));
                    let dropped = self.folded.remove(finished.unwrap_or(0));
                    crate::diagnostic!(serde_json::json!({
                        "component": "desk",
                        "kind": "desk.fold_dropped",
                        "thread": self.number,
                        "item": dropped,
                        "standing": finished.is_none(),
                        "cap": FOLDED_ASKS,
                    }));
                }
                self.folded.push(item);
                true
            }
            _ => false,
        }
    }

    /// The fold of the question named after `item` goes with its question
    /// (answered or replaced), so it holds no room under the cap.
    pub(crate) fn unfold(&mut self, item: u64) {
        self.folded.retain(|folded| *folded != item);
    }

    /// The questions its agents put to the operator that still wait, folded
    /// ones too, the oldest first.
    pub(crate) fn waiting_asks(&self) -> impl DoubleEndedIterator<Item = &ThreadAsk> {
        self.earlier_asks.iter().chain(&self.ask)
    }

    /// Where the conversation stands, as a phone compares it (mission-186):
    /// what its bots last said and all of theirs that waits for the
    /// operator's answer, by item, so it moves whenever one says or asks
    /// something and for nothing else: not the operator's own words, a name
    /// or a restart. Empty while it is not known.
    pub(crate) fn stand(&self) -> String {
        self.said.as_ref().map_or_else(String::new, |said| {
            let asks: Vec<_> = self
                .waiting_asks()
                .map(|ask| ask.item.to_string())
                .collect();
            format!("{said}/{}", asks.join(","))
        })
    }

    /// The waiting question on card `item`.
    pub(crate) fn waiting_ask(&self, item: u64) -> Option<&ThreadAsk> {
        self.waiting_asks().find(|ask| ask.item == item)
    }

    /// The line lets go of question `item`, `body` saying so first; its card
    /// there is the caller's to settle. [`ThreadBody::settled_ask`] never
    /// passes a question that still waits, whose card a lost body would then
    /// not get back.
    pub(crate) fn take_ask(&mut self, body: &mut ThreadBody, item: u64) -> Option<ThreadAsk> {
        let ask = self.drop_ask(item)?;
        if self.waiting_asks().all(|waits| waits.item > ask.item) {
            body.settled_ask = body.settled_ask.max(ask.item);
        }
        Some(ask)
    }

    /// Question `item` waits no more, with no answer kept.
    pub(crate) fn drop_ask(&mut self, item: u64) -> Option<ThreadAsk> {
        let ask = match self.earlier_asks.iter().position(|ask| ask.item == item) {
            Some(at) => self.earlier_asks.remove(at),
            None => {
                let ask = self.ask.take_if(|ask| ask.item == item)?;
                self.ask = self.earlier_asks.pop();
                ask
            }
        };
        self.unfold(ask.item);
        Some(ask)
    }

    /// `ask`, just asked, waits, beside those that wait already. It is the
    /// run's the thread works for, but Hide's own, a call or a question about
    /// lost work, which names whose it is or is no run's.
    pub(crate) fn hold_ask(&mut self, mut ask: ThreadAsk) {
        if ask.call.is_none() && ask.lost.is_none() {
            ask.automation = self.run.as_ref().map(|run| run.automation.clone());
        }
        self.earlier_asks.extend(self.ask.replace(ask));
    }

    /// Those of [`Self::waiting_asks`] the operator did not fold.
    pub(crate) fn open_asks(&self) -> impl DoubleEndedIterator<Item = &ThreadAsk> {
        self.waiting_asks().filter(|ask| !self.folds(ask.item))
    }

    /// Its agent's own question (`hide thread ask`) while it waits and the
    /// operator did not fold it: of several, the oldest they have not read,
    /// else the oldest.
    pub(crate) fn open_ask(&self) -> Option<&ThreadAsk> {
        self.first_open_ask(|_| true)
    }

    /// [`Self::open_ask`] among those a run of automation `id` waits on: its
    /// call, or what its agent asked in its turn.
    pub(crate) fn open_ask_of(&self, id: &str) -> Option<&ThreadAsk> {
        self.first_open_ask(|ask| ask.call.as_deref().or(ask.automation.as_deref()) == Some(id))
    }

    fn first_open_ask(&self, theirs: impl Fn(&ThreadAsk) -> bool) -> Option<&ThreadAsk> {
        let mut asks = self.open_asks().filter(|ask| theirs(ask)).peekable();
        let first = asks.peek().copied();
        asks.find(|ask| !self.question_read(Some(ask.item)))
            .or(first)
    }

    /// Every question Hide AI read in the thread's replies that still waits,
    /// folded or not, oldest first: the ones a turn went by over, then the
    /// last reply's. A reply its bot told in the main conversation with a card
    /// of its own asks there and not here.
    pub(crate) fn prose_questions(&self) -> impl Iterator<Item = StandingQuestion> + '_ {
        let newest = self
            .verdict
            .as_ref()
            .filter(|verdict| verdict.question)
            .map(|verdict| StandingQuestion {
                reply: verdict.reply,
                line: verdict.line.clone(),
                at_ms: self.last_at_ms,
                ids: verdict.ids.clone(),
            });
        let relayed = self.relayed.map(|relayed| relayed.reply);
        self.standing
            .iter()
            .cloned()
            .chain(newest)
            .filter(move |question| relayed != Some(question.reply))
            .filter(|_| !self.is_conversation())
    }

    /// The questions of its replies the operator did not fold, while no
    /// question of its agent's own stands over them (B18).
    pub(crate) fn open_questions(&self) -> impl Iterator<Item = StandingQuestion> + '_ {
        self.prose_questions()
            .filter(|question| !self.folds(question.reply) && self.open_ask().is_none())
    }

    /// The one of them that leads: the first the operator has not read, else
    /// the first.
    pub(crate) fn open_question(&self) -> Option<StandingQuestion> {
        let mut questions = self.open_questions().peekable();
        let first = questions.peek().cloned();
        questions
            .find(|question| !self.operator_read(question.reply))
            .or(first)
    }

    /// A turn of the thread starts: the last reply's question goes on waiting
    /// among the ones before it, and `said`, the operator's own words that
    /// begin the turn, answer every question, or the ones they name.
    pub(crate) fn turn_begins(&mut self, said: Option<&str>) {
        let newest = self.prose_questions().last();
        if let Some(verdict) = &mut self.verdict
            && std::mem::take(&mut verdict.question)
            && let Some(question) = newest.filter(|one| one.reply == verdict.reply)
        {
            self.stands(question);
        }
        if let Some(said) = said {
            self.operator_said(said);
        }
    }

    /// The operator's own words answer every question of the thread's replies,
    /// or the ones they name (`session_answer`).
    pub(crate) fn operator_said(&mut self, said: &str) {
        let named = crate::session_answer::named_questions(said);
        self.standing
            .retain(|question| !crate::session_answer::settles(&named, &question.line));
    }

    /// `question` waits among the ones of earlier replies, one a reply.
    pub(crate) fn stands(&mut self, question: StandingQuestion) {
        self.standing.retain(|held| held.reply != question.reply);
        if self.standing.len() >= STANDING_QUESTIONS {
            let dropped = self.standing.remove(0);
            crate::diagnostic!(serde_json::json!({
                "component": "desk", "kind": "desk.questions_capped",
                "thread": self.number, "reply": dropped.reply, "limit": STANDING_QUESTIONS,
            }));
        }
        self.standing.push(question);
    }

    /// The record's questions `ids` are settled: a reply's question goes once
    /// each it asked is. Whether one went.
    pub(crate) fn settle_questions(&mut self, ids: &[String]) -> bool {
        let settle = |held: &mut Vec<String>| {
            let asked = !held.is_empty();
            held.retain(|id| !ids.contains(id));
            asked && held.is_empty()
        };
        let before = self.standing.len();
        self.standing
            .retain_mut(|question| !settle(&mut question.ids));
        let mut went = self.standing.len() != before;
        if let Some(verdict) = &mut self.verdict
            && settle(&mut verdict.ids)
        {
            went |= std::mem::take(&mut verdict.question);
        }
        went
    }

    /// The item a read of the thread goes through: its last reply, or its
    /// agent's question card when that came after it (a turn still running,
    /// or one that asked and wrote nothing after), so the operator who reads
    /// the thread has read the question it shows.
    pub(crate) fn newest_read(&self) -> Option<u64> {
        self.newest_reply()
            .max(self.waiting_asks().map(|ask| ask.item).max())
    }

    /// The last thing there is to read: its last reply, or an item put to
    /// the operator after it.
    pub(crate) fn newest_reply(&self) -> Option<u64> {
        self.last_reply
            .max(self.last_answer)
            .max(Some(self.marked))
            .filter(|id| *id != 0)
    }

    /// Puts `item` to the operator to read whatever its turn says.
    pub(crate) fn mark_for_reading(&mut self, item: u64) {
        self.marked = self.marked.max(item);
    }

    /// How Hide AI read the end of the last thing there is to read: none
    /// while it is not judged, for a reply cut short, which never is, and
    /// for a notice.
    pub(crate) fn newest_verdict(&self) -> Option<StopVerdict> {
        self.verdict
            .as_ref()
            .filter(|verdict| Some(verdict.reply) == self.newest_reply())
            .and_then(|verdict| verdict.end)
            .and_then(StopVerdict::of)
    }

    /// A session the thread started joins its line once (D-28); past
    /// [`MAX_SPAWNED`] the oldest that `holds` says no longer holds a place
    /// leaves, and none leaves while every one still does.
    pub(crate) fn add_spawned(&mut self, intent: &str, at_ms: u64, holds: impl Fn(&str) -> bool) {
        if self.spawned.iter().any(|spawned| spawned.intent == intent) {
            return;
        }
        if self.spawned.len() >= MAX_SPAWNED
            && let Some(at) = self
                .spawned
                .iter()
                .position(|spawned| !holds(&spawned.intent))
        {
            let cut = self.spawned.remove(at);
            crate::diagnostic!(serde_json::json!({
                "component": "desk",
                "kind": "desk.spawned_cut",
                "thread": self.number,
                "intent": cut.intent,
            }));
        }
        self.spawned.push(ThreadSpawned {
            intent: intent.to_owned(),
            at_ms,
            session: None,
            project: None,
        });
    }

    /// Records that the thread worked in `project`, once, the one way each
    /// source records it (the bot's start folder at the start, a session
    /// that started, a file its bot opened); `gone` says which recorded
    /// project Hide knows is gone, the only kind that makes room at
    /// [`MAX_THREAD_PROJECTS`].
    pub(crate) fn record_project(
        &mut self,
        project: ThreadProject,
        gone: impl Fn(&str) -> bool,
    ) -> Recorded {
        if self.holds_project(&project.id) {
            return Recorded::Already;
        }
        if self.projects.len() < MAX_THREAD_PROJECTS {
            self.projects.push(project);
            return Recorded::Added;
        }
        let first = !self.projects_cut;
        self.projects_cut = true;
        let Some(at) = self.projects.iter().position(|known| gone(&known.id)) else {
            return Recorded::Full { first };
        };
        let dropped = self.projects.remove(at);
        self.projects.push(project);
        Recorded::Replaced { dropped }
    }

    /// Records that a session the thread started conducts mission `id`;
    /// whether the line changed. At [`MAX_THREAD_MISSIONS`] the oldest
    /// mission `finished` says ended (or Hide no longer holds) makes room;
    /// with none, the new one is left out and `Err` names the cap, which the
    /// caller logs (engineering #15).
    pub(crate) fn record_mission(
        &mut self,
        id: &str,
        finished: impl Fn(&str) -> bool,
    ) -> Result<bool, usize> {
        if self.missions.iter().any(|known| known == id) {
            return Ok(false);
        }
        if self.missions.len() >= MAX_THREAD_MISSIONS {
            let at = self
                .missions
                .iter()
                .position(|known| finished(known))
                .ok_or(MAX_THREAD_MISSIONS)?;
            self.missions.remove(at);
        }
        self.missions.push(id.to_owned());
        Ok(true)
    }

    /// Mission `mission`, which the line records, closed: the thread is a
    /// line to read until a window shows it. Whether the line changed. A
    /// mission it no longer records is let go, so the list stays within the
    /// missions it records.
    pub(crate) fn note_mission_ended(&mut self, mission: &str) -> bool {
        if !self.missions.iter().any(|known| known == mission)
            || self.ended_missions.iter().any(|known| known == mission)
        {
            return false;
        }
        let missions = &self.missions;
        self.ended_missions.retain(|known| missions.contains(known));
        self.ended_missions.push(mission.to_owned());
        true
    }

    /// A window showed the thread, its missions' end cards with it: the
    /// ends are read. Whether any was unread.
    pub(crate) fn read_mission_ends(&mut self) -> bool {
        !std::mem::take(&mut self.ended_missions).is_empty()
    }

    /// Holds the operator's answer to one of its missions until a read of
    /// its body draws it; past [`ANSWERS_TO_DRAW`] the oldest goes. Whether
    /// one was dropped for it.
    pub(crate) fn hold_answer(&mut self, answer: MissionAnswerToDraw) -> bool {
        self.answers_to_draw.push(answer);
        let over = self.answers_to_draw.len().saturating_sub(ANSWERS_TO_DRAW);
        self.answers_to_draw.drain(..over);
        over > 0
    }

    /// Whether the line already records the project `id`.
    pub(crate) fn holds_project(&self, id: &str) -> bool {
        self.projects.iter().any(|known| known.id == id)
    }

    /// Takes the projects an older Hide kept on the line's sessions into
    /// the line's record through [`Self::record_project`], in the order its
    /// sessions started: at most [`MAX_SPAWNED`] sessions held them, so they
    /// fit the cap, and nothing is known gone while the index loads; a start
    /// reads it again until the next index write leaves them out.
    fn fold_projects(&mut self) {
        let older: Vec<ThreadProject> = self
            .spawned
            .iter_mut()
            .filter_map(|spawned| spawned.project.take())
            .collect();
        for project in older {
            self.record_project(project, |_| false);
        }
    }

    /// Whether a message of the thread can go to its agent once a seat is
    /// its: nothing holds its line (a stop only the operator answers), and
    /// either the line runs or a message goes ahead of it. Dispatch's
    /// wanting list, the seat a thread keeps and the waiting state all read
    /// this one rule.
    pub(crate) fn can_go(&self) -> bool {
        !self.held() && ((self.queued > 0 && !self.paused) || self.once > 0)
    }

    /// Since when its work stands stopped with `다시 시도` left to the
    /// operator, the name of that stop in its `확인할 것`: its turn failed, or
    /// its process ended with a message not answered or one waiting behind
    /// it. A process that ended once everything was answered holds nothing
    /// up, since the next message opens another. A sign-in is said by what
    /// it holds up, and the main conversation's own stop stands in it with
    /// the same press.
    pub(crate) fn stop_since(&self) -> Option<u64> {
        (!self.is_conversation() && self.stop_holds()).then_some(self.last_at_ms)
    }

    /// Whether its stop holds something up that `다시 시도` takes on
    /// ([`Self::stop_since`]).
    fn stop_holds(&self) -> bool {
        match self.stopped {
            Some(ThreadStopped::Failed) => true,
            Some(ThreadStopped::Process) => {
                self.queued > 0
                    || self.last_reply_cut
                    || self.last_reply_at_ms.is_none_or(|at| at < self.last_at_ms)
            }
            Some(ThreadStopped::SignIn) | None => false,
        }
    }

    /// Whether it stands stopped with an answer unfinished or a message held:
    /// a stop that holds something up, a sign-in, ■, a turn an end of Hide
    /// cut. Its process ending with everything answered leaves none, and
    /// neither does the operator's stop of the mission it conducts.
    pub(crate) fn unfinished(&self) -> bool {
        self.stop_holds()
            || self.stopped == Some(ThreadStopped::SignIn)
            || self.paused
            || self.cut_turn().is_some()
    }

    /// Whether its waiting messages are held until the operator acts: its
    /// process stopped under it, its agent's account has no usage left, so
    /// each would only stop there in turn, or its agent refused it for the
    /// sign-in (`다시 시작` or a reply to it answers that, and for the sign-in a turn
    /// of its agent answered in any thread, `desk_signed_in`), or an end of
    /// Hide cut its turn and the person has not said whether its bot goes on.
    /// A stop is the old agent's: another agent chosen for the next turn
    /// (`switch`) is not held by it.
    pub(crate) fn held(&self) -> bool {
        self.switch.is_none()
            && matches!(
                self.stopped,
                Some(ThreadStopped::Process | ThreadStopped::SignIn)
            )
            || self.stopped_limit().is_some()
            || self.cut_turn().is_some()
    }

    /// The agent and profile the thread's next turn runs on: the one the
    /// operator chose for it while it waits to open (`switch`), else its
    /// own.
    pub(crate) fn runs_next(&self) -> (Option<AdapterId>, Option<&str>) {
        match &self.switch {
            Some(switch) => (switch.agent, switch.profile.as_deref()),
            None => (self.agent, self.profile.as_deref()),
        }
    }

    /// What the line alone says is still to do: a message to go to its
    /// agent, a stop `다시 시작` answers, a wait for a seat, its agent's
    /// question waiting for the operator, a turn under way or cut. The
    /// runtime's `has_work` adds what its seat and sessions hold; at a start,
    /// before any seat, this is the whole rule.
    pub(crate) fn has_own_work(&self) -> bool {
        // One whose bot answers in the room owes nothing once its last reply
        // was judged, though work it left running may still come back.
        let owed = self
            .in_room
            .as_ref()
            .is_none_or(|room| room.settled != self.last_reply);
        (self.reporting && self.last_reply.is_some() && owed)
            || self.queued > 0
            || self.stopped.is_some()
            || self.line_since_ms.is_some()
            || self.ask.is_some()
            || self.turn.is_some()
            // A hidden seat's turn a stop cut, and what a thread waits on a
            // bot of another device for (PRD bot-other-device).
            || self
                .asked
                .as_ref()
                .is_some_and(|asked| {
                    asked.behind || asked.said.iter().any(|said| said.end.is_none())
                })
            || self
                .away
                .iter()
                .filter_map(|bot| bot.seat.as_ref())
                .any(|seat| !seat.said.is_empty() || !seat.cards.is_empty())
    }

    /// Reads what the row shows of the body: the replies, the last reply
    /// and its preview, the waiting messages, the last time.
    pub(crate) fn summarize(&mut self, body: &ThreadBody) {
        self.files = file_count(&body.head.attachments);
        self.attachments = row_attachments(&body.head.attachments);
        let items = &body.conversation.items;
        self.replies = body
            .conversation
            .archive
            .reply_count(body.head.item)
            .saturating_add(
                items
                    .iter()
                    .filter(|item| match item {
                        DeskItem::User { id, .. } => *id != body.head.item,
                        DeskItem::Reply { .. } => item.is_own_reply(),
                        _ => false,
                    })
                    .count() as u32,
            );
        let last = items.iter().rev().find_map(|item| match item {
            DeskItem::Reply { id, at_ms, .. } if item.is_own_reply() => Some((*id, *at_ms, item)),
            _ => None,
        });
        let previous = self.last_answer.or(self.last_reply);
        let archived = last.is_none() && body.conversation.archive.last_reply_part != 0;
        if !archived {
            self.last_reply = last.map(|(id, _, _)| id);
        }
        let answer = items.iter().rev().find_map(|item| match item {
            DeskItem::Reply {
                id, wake: false, ..
            } if item.is_own_reply() => Some(*id),
            _ => None,
        });
        // The answer before a wake's reply may be in the archive already.
        let answer = previous.max(answer);
        self.last_answer = (answer != self.last_reply).then_some(answer.unwrap_or(0));
        if !archived {
            self.last_reply_at_ms = last.map(|(_, at_ms, _)| at_ms);
            self.last_reply_cut = last.is_some_and(|(_, _, item)| {
                matches!(
                    item,
                    DeskItem::Reply {
                        state: DeskReplyState::Stopped,
                        ..
                    }
                )
            });
            self.preview = last.and_then(|(_, _, item)| preview(item, items));
        }
        self.queued = body.queued.len() as u32;
        self.once = body.queued.iter().filter(|message| message.once).count() as u32;
        if body.queued.is_empty() {
            self.paused = false;
        }
        let newest = items
            .iter()
            .rev()
            .find_map(|item| match item {
                DeskItem::User { at_ms, .. } | DeskItem::Reply { at_ms, .. } => Some(*at_ms),
                _ => None,
            })
            .unwrap_or(self.at_ms);
        self.last_at_ms = self.last_at_ms.max(newest);
        let last_said = items.iter().rev().find_map(|item| match item {
            DeskItem::Reply { id, text, .. } if item.is_own_reply() => Some((*id, text.len())),
            _ => None,
        });
        // With every reply in the archive none was said since; with none at
        // all the conversation has said nothing yet.
        if last_said.is_some() || !archived {
            let (id, length) = last_said.unwrap_or_default();
            let approvals: Vec<_> = items
                .iter()
                .filter_map(|item| match item {
                    DeskItem::Approval {
                        id,
                        state: crate::model::DeskApprovalState::Waiting,
                        ..
                    } => Some(id.to_string()),
                    _ => None,
                })
                .collect();
            self.said = Some(format!("{id}:{length}/{}", approvals.join(",")));
        }
    }

    /// Settles the line's questions with `body` as it was read: those that
    /// wait are the line's (an ask is answered only once the index holding
    /// it is on disk), but for each the body says is over, which it was
    /// before the index that lets it go. Each is read by its own card, so
    /// what became of a newer one says nothing of an older: the card holds
    /// an answer, or was closed by its number ([`ThreadBody::settled_ask`]),
    /// or is in the body no more and its number is settled. A question that
    /// still waits has its card waiting, made again from the line when the
    /// body lost it, or taken back from a newer card whose ask was never
    /// answered; every other card that still waits is closed, since its ask
    /// never reached the index. Whether anything changed (review round 2,
    /// S3).
    pub(crate) fn settle_ask(&mut self, body: &mut ThreadBody) -> bool {
        let mut changed = std::mem::take(&mut body.conversation.archive.recovered);
        if changed {
            self.summarize(body);
            self.line_since_ms = None;
        }
        let settled = body.settled_ask.max(body.conversation.archive.closed_ask);
        let waiting: Vec<ThreadAsk> = self.waiting_asks().cloned().collect();
        for ask in waiting {
            let card = body
                .conversation
                .items
                .iter_mut()
                .find(|item| item.id() == ask.item);
            let over = match card {
                Some(DeskItem::Ask {
                    answer: Some(_), ..
                }) => true,
                Some(DeskItem::Ask { replaced, .. }) => {
                    let over = *replaced && ask.item <= settled;
                    changed |= !over && std::mem::replace(replaced, false);
                    over
                }
                _ if ask.item <= settled => true,
                _ => {
                    body.conversation.keep(ask.card());
                    changed = true;
                    false
                }
            };
            if over {
                self.drop_ask(ask.item);
                changed = true;
            }
        }
        for item in &mut body.conversation.items {
            if let DeskItem::Ask {
                id,
                answer: None,
                replaced: replaced @ false,
                ..
            } = item
                && self.waiting_ask(*id).is_none()
            {
                *replaced = true;
                changed = true;
            }
        }
        changed
    }

    /// Whether a reply, or a mission's end ([`ThreadLine::ended_missions`]),
    /// stands unread. `last_reply` and `seen` (and
    /// `question_read`'s reply) compare numbers of replies and question
    /// cards, which `Conversation::next_id` gives when the item is placed,
    /// so among them a larger number is a later item. A user message keeps
    /// the number it was answered with while it waits, so no such order
    /// holds for it: a connection reading on from an item uses
    /// [`ThreadBody::placed_after`], never a comparison of numbers.
    pub(crate) fn unread(&self) -> bool {
        self.reply_unread() || !self.ended_missions.is_empty()
    }

    /// Whether its last reply, or an item put to the operator, stands
    /// unread, apart from a mission's end.
    pub(crate) fn reply_unread(&self) -> bool {
        self.newest_reply()
            .is_some_and(|reply| self.not_read(reply))
    }

    /// The last reply that answers the operator: its last reply, or one
    /// before the replies of turns that answer no one they have to read.
    fn answer(&self) -> Option<u64> {
        self.last_answer.or(self.last_reply)
    }

    /// How an answer to the operator they have not read ended: finished once
    /// Hide AI read one so, whatever came after it; else as it read the
    /// newest turn, which is what a session's row goes by (`settle_wait`).
    pub(crate) fn unread_answer(&self) -> Option<StopVerdict> {
        if self.not_read(self.finished_answer) {
            return Some(StopVerdict::Finished);
        }
        self.answer()
            .filter(|answer| self.not_read(*answer))
            .and_then(|_| self.newest_verdict())
    }

    /// Hide AI read the end of reply `reply` as `end`, which an answer keeps
    /// ([`Self::finished_answer`]). Whether that moved.
    pub(crate) fn answer_judged(&mut self, reply: u64, end: LabelEnd) -> bool {
        if self.answer() != Some(reply) {
            return false;
        }
        let finished = match StopVerdict::of(end) {
            Some(StopVerdict::Finished) => reply,
            // Judged again as not finished; an earlier one stands.
            _ if self.finished_answer == reply => 0,
            _ => self.finished_answer,
        };
        std::mem::replace(&mut self.finished_answer, finished) != finished
    }

    /// Whether an item put to the operator to read stands unread.
    pub(crate) fn marked_unread(&self) -> bool {
        self.not_read(self.marked)
    }

    /// A reply a bot automation's run ended with (`run_read`) is read.
    fn not_read(&self, item: u64) -> bool {
        item > self.seen.max(self.run_read)
    }

    /// Whether the operator read the reply `reply` that a question Hide AI
    /// read stands on, the thread's own or a session's the thread left open
    /// (none: the operator had no reply to read). The one rule both follow: read, the
    /// question leaves Needs You and rests (PRD Hide Bot 2 D-30).
    pub(crate) fn question_read(&self, reply: Option<u64>) -> bool {
        reply.is_some_and(|reply| self.seen >= reply)
    }

    /// Whether the operator read the reply `reply` in the thread itself, not
    /// only its result as the thread's bot told it.
    pub(crate) fn operator_read(&self, reply: u64) -> bool {
        self.seen >= reply && self.bot_told != reply
    }

    /// Its bot told the reply `reply` in the main conversation, so it is no
    /// line to read any more.
    pub(crate) fn read_as_told(&mut self, reply: u64) {
        if self.seen < reply {
            self.seen = reply;
            self.bot_told = reply;
        }
    }

    /// What it holds read now ([`Self::unread_to`]).
    pub(crate) fn read_state(&self) -> ReadState {
        ReadState {
            newest: self.newest_read(),
            seen: self.seen,
            bot_told: self.bot_told,
            ended_missions: self.ended_missions.clone(),
        }
    }

    /// Takes back every read since `before`, while nothing came after what the
    /// last of them, which began at `last`, read; whether that left anything
    /// unread.
    pub(crate) fn unread_to(&mut self, before: ReadState, last: &ReadState) -> bool {
        if last.newest != self.newest_read() {
            return false;
        }
        if self.seen == before.seen && self.ended_missions == before.ended_missions {
            return false;
        }
        self.seen = before.seen;
        self.bot_told = before.bot_told;
        if let Some(room) = &mut self.in_room {
            room.unshown_past(before.seen);
        }
        self.ended_missions = before.ended_missions;
        true
    }

    /// The operator reads the thread through item `through`; whether that
    /// read anything they had not.
    pub(crate) fn read_through(&mut self, through: u64) -> bool {
        let told = self.bot_told != 0 && self.bot_told <= through;
        if told {
            self.bot_told = 0;
        }
        let newer = through > self.seen;
        self.seen = self.seen.max(through);
        newer || told
    }

    /// Whether a question Hide AI read in a reply of the thread still waits
    /// ([`Self::prose_questions`]).
    pub(crate) fn asks(&self) -> bool {
        self.prose_questions().next().is_some()
    }

    /// The usage limit it is stopped at, until its next turn starts or
    /// another agent is chosen for it.
    pub(crate) fn stopped_limit(&self) -> Option<crate::model::DeskLimit> {
        let stopped = self.stopped == Some(ThreadStopped::Failed) && self.switch.is_none();
        self.limit.clone().filter(|_| stopped)
    }

    /// Hide AI's one line about the reply the preview shows (D-30): only
    /// while that reply is the last one and has words, so a newer reply
    /// with no verdict yet shows its own first line.
    pub(crate) fn summary(&self) -> Option<&str> {
        let verdict = self.verdict.as_ref()?;
        (Some(verdict.reply) == self.last_reply
            && matches!(self.preview, Some(ThreadPreview::Text { .. }))
            && !verdict.line.trim().is_empty())
        .then_some(verdict.line.as_str())
    }
}

/// The preview of `reply`: its words from the first line that has any, at
/// most `PREVIEW_CHARS`, so a screen that drops Markdown marks still finds
/// words past a line of marks alone (a code fence's opening line); else the
/// first session it started or letter it handed, which its lines name among
/// `items` (they came while it ran, so before it).
fn preview(reply: &DeskItem, items: &[DeskItem]) -> Option<ThreadPreview> {
    let DeskItem::Reply { text, lines, .. } = reply else {
        return None;
    };
    let words = text.trim();
    if !words.is_empty() {
        return Some(ThreadPreview::Text {
            text: words.chars().take(PREVIEW_CHARS).collect(),
        });
    }
    let named: Vec<u64> = lines
        .iter()
        .filter_map(|line| match line {
            crate::model::DeskTurnLine::Item { id, .. } => Some(*id),
            _ => None,
        })
        .collect();
    named
        .iter()
        .filter_map(|id| items.iter().find(|item| item.id() == *id))
        .find_map(|item| match item {
            DeskItem::Job { job_id, .. } => Some(ThreadPreview::Job {
                job_id: job_id.clone(),
            }),
            DeskItem::Handed { name, line, .. } => Some(ThreadPreview::Handed {
                name: name.clone(),
                line: line.clone(),
            }),
            _ => None,
        })
}

/// The first post (D-02): whole, as the operator sent it, with the id it
/// has in the thread's own conversation (none for thread 1 moved from
/// `desk.json`, whose post is its title alone).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadHead {
    #[serde(default)]
    pub item: u64,
    pub text: String,
    #[serde(default)]
    pub mentions: Vec<DeskMention>,
    #[serde(default)]
    pub attachments: Vec<DeskAttachment>,
    pub at_ms: u64,
}

/// One thread's file: its first post, its conversation and its waiting
/// messages.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadBody {
    pub number: u64,
    /// Its bot again, as its line names it: an older Hide writes the index
    /// without it, and a body it never wrote again still says it
    /// ([`restore`], PRD Hide Bot 2 B30).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<String>,
    pub head: ThreadHead,
    #[serde(deserialize_with = "super::conversation_leniently")]
    pub conversation: Conversation,
    #[serde(default)]
    pub queued: Vec<DeskQueuedMessage>,
    /// Every question card up to this one is over: it only grows, passes no
    /// question that still waits ([`ThreadLine::take_ask`]), and is written
    /// with the answer before the index lets the question go, so one at or
    /// below it never waits again, whatever the cap cut from the
    /// conversation ([`ThreadLine::settle_ask`]).
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub settled_ask: u64,
    /// The replies of bots of other devices these words hold (PRD
    /// bot-other-device): written with the reply, before the index lets the
    /// message it answers go, so one that comes again after a stop between
    /// the two writes is placed once. The newest [`away::AWAY_SAID_MAX`] of
    /// each of the two bots a thread has, past which none can come again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heard: Vec<away::HeardReply>,
    /// What only Hide knows of the turn under way, for the Hide that takes
    /// its room over. An older Hide reads past it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<Box<turn::TurnKept>>,
    /// What an end of Hide cut a turn with, of what the thread's sessions and
    /// its bot's threads owe it, after its agent got it: given again, it goes
    /// with a word that part of it may be done, until an agent got that
    /// (`cut.rs`). An older Hide reads past it.
    #[serde(default, skip_serializing_if = "turn::TurnRead::is_empty")]
    pub given: turn::TurnRead,
}

impl ThreadBody {
    /// What is kept of the turn `mark` marks; the record of another turn, which
    /// a stop between the two files can leave, says nothing of it.
    pub(crate) fn kept_of(&self, mark: &turn::ThreadTurn) -> Option<&turn::TurnKept> {
        self.turn.as_deref().filter(|kept| kept.at_ms == mark.at_ms)
    }

    /// Whether the operator wrote message `item`; one the conversation holds
    /// no more is taken as theirs, so its answer is never held back.
    pub(crate) fn operator_said(&self, item: u64) -> bool {
        self.conversation
            .items
            .iter()
            .rev()
            .find_map(|placed| match placed {
                DeskItem::User { id, author, .. } if *id == item => Some(author.is_operator()),
                _ => None,
            })
            .unwrap_or(true)
    }

    /// Whether `said` was heard and is over here ([`Self::hear`]).
    pub(crate) fn heard(&self, said: &str) -> bool {
        self.heard.iter().any(|heard| heard.said == said)
    }

    /// Keeps that what `said` names is over here, as item `item`: a message
    /// by its reply, a card by its answer, lost work by what the person said.
    pub(crate) fn hear(&mut self, said: &str, item: Option<u64>) {
        let over = (self.heard.len() + 1).saturating_sub(2 * away::AWAY_SAID_MAX);
        self.heard.drain(..over);
        self.heard.push(away::HeardReply {
            said: said.to_owned(),
            item,
        });
    }
}

/// The move of `desk.json`'s one conversation (D-17): what it held when it
/// moved, so the same conversation found there again (the process ended
/// between the index's write and `desk.json`'s) moves nothing twice.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadsMigrated {
    pub generation: u64,
    pub next_id: u64,
    pub items: u64,
    pub queued: Vec<u64>,
    /// When its newest message or reply was written, so a conversation an
    /// older Hide wrote after a downgrade, of the same size and ids, is not
    /// taken for the one that moved (review round 2, O2).
    #[serde(default)]
    pub newest_item_ms: u64,
}

impl ThreadsMigrated {
    fn of(stored: &Stored) -> Self {
        Self {
            generation: stored.conversation.generation,
            next_id: stored.conversation.next_id,
            items: stored.conversation.items.len() as u64,
            queued: stored.queued.iter().map(|message| message.id).collect(),
            newest_item_ms: stored
                .conversation
                .items
                .iter()
                .filter_map(|item| match item {
                    DeskItem::User { at_ms, .. } | DeskItem::Reply { at_ms, .. } => Some(*at_ms),
                    _ => None,
                })
                .max()
                .unwrap_or(0),
        }
    }
}

/// The index: the number the next thread takes, which only grows (D-17),
/// the move's mark, and the lines, oldest first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadIndex {
    pub next_number: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub migrated: Option<ThreadsMigrated>,
    /// Written by a build that keeps each line's bot: an index without it
    /// was written by an older Hide, which leaves a line's bot out
    /// ([`restore`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bots: bool,
    #[serde(default)]
    pub lines: Vec<ThreadLine>,
}

impl Default for ThreadIndex {
    fn default() -> Self {
        Self {
            next_number: 1,
            migrated: None,
            bots: true,
            lines: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct File<T> {
    schema_version: u32,
    #[serde(flatten)]
    value: T,
}

/// What the save thread writes: the threads, and the bots their files name
/// (`super::bots`), so one line orders them all.
pub(crate) enum ThreadFile {
    Index(ThreadIndex, Arc<AtomicU64>),
    Body(Box<ThreadBody>),
    Bots(Box<super::bots::BotList>),
}

impl ThreadFile {
    // The bootstrap migration and fixtures have no concurrent writer.
    fn index(index: ThreadIndex) -> Self {
        let next = index.next_number;
        Self::Index(index, Arc::new(AtomicU64::new(next)))
    }
}

/// A file's bytes, never past the cap its read takes (review m9): one the
/// read would refuse is not written, and the file before it stays.
fn encode(file: &ThreadFile) -> Result<Vec<u8>, String> {
    let (bytes, cap) = match file {
        ThreadFile::Bots(list) => return super::bots::encode(list),
        ThreadFile::Index(index, _) => (
            serde_json::to_vec(&File {
                schema_version: SCHEMA_VERSION,
                value: rooms::posts(index),
            }),
            INDEX_READ_CAP,
        ),
        ThreadFile::Body(body) => (
            serde_json::to_vec(&File {
                schema_version: if body.conversation.archive.empty() {
                    SCHEMA_VERSION
                } else {
                    PAGED_BODY
                },
                value: body,
            }),
            BODY_READ_CAP,
        ),
    };
    let bytes = bytes.map_err(|error| format!("could not be encoded: {error}"))?;
    if bytes.len() as u64 > cap {
        return Err(format!(
            "is {} bytes, past the {cap} a read takes",
            bytes.len()
        ));
    }
    Ok(bytes)
}

/// A line's agent as written, and none for a text that is no kind at all (a
/// later build's rule for an id, a hand edit), said in the log: read as a
/// kind it failed the whole index, and every thread with it.
fn kind_or_none<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<AdapterId>, D::Error> {
    let Some(kind) = Option::<String>::deserialize(deserializer)? else {
        return Ok(None);
    };
    let agent = AdapterId::named(&kind);
    if agent.is_none() {
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk.thread_agent_left_out",
        }));
    }
    Ok(agent)
}

fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    let file: File<T> =
        serde_json::from_slice(bytes).map_err(|error| format!("could not be decoded: {error}"))?;
    if file.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "has schema version {}, expected {SCHEMA_VERSION}",
            file.schema_version
        ));
    }
    Ok(file.value)
}

/// The thread folder's writer, kept by the runtime; every write runs on its
/// save thread, never under the lock. It writes `bots.json` too, before any
/// thread file waiting (PRD Hide Bot 2 review round 1): a thread is never on
/// disk naming a bot the list on disk lacks, and a delete's mark is on disk
/// before any of its threads goes.
pub(crate) struct ThreadStore {
    dir: PathBuf,
    bots: PathBuf,
    files: LatestFiles<ThreadFile>,
    // Only the writer advances this after committing the post projection.
    published: Arc<AtomicU64>,
}

impl ThreadStore {
    pub(crate) fn new(dir: PathBuf, bots: PathBuf) -> Self {
        Self {
            dir,
            bots,
            published: Arc::new(AtomicU64::new(1)),
            files: LatestFiles::new("hide-desk-threads-save", "desk", "desk_threads", encode)
                .with_companions(rooms::companions, rooms::committed),
        }
    }

    pub(crate) fn restored(&self, next: u64) {
        self.published.store(next, Ordering::Relaxed);
    }

    /// Saves the bots, before every thread file waiting; `after` runs once
    /// the list is on disk.
    pub(crate) fn save_bots(
        &self,
        list: super::bots::BotList,
        after: Vec<crate::latest_file::After>,
    ) -> crate::latest_file::Written {
        self.files.save_then(
            self.bots.clone(),
            ThreadFile::Bots(Box::new(list)),
            Tier::Base,
            after,
        );
        self.files.written(self.bots.clone())
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Saves the index, with the wait for it, or a newer one, to reach the
    /// disk, and `after` run once it is there.
    pub(crate) fn save_index_then(
        &self,
        index: ThreadIndex,
        after: Vec<crate::latest_file::After>,
    ) -> crate::latest_file::Written {
        let path = hide_kit::layout::desk_threads_index(&self.dir);
        self.files.save_then(
            path.clone(),
            ThreadFile::Index(index, self.published.clone()),
            Tier::Root,
            after,
        );
        self.files.written(path)
    }

    pub(crate) fn save_body(&self, body: ThreadBody) {
        self.files.save(
            hide_kit::layout::desk_thread_file(&self.dir, body.number),
            ThreadFile::Body(Box::new(body)),
            Tier::Leaf,
        );
    }

    /// Removes a swept thread's file, after the index that dropped its line.
    pub(crate) fn remove_body(&self, number: u64) {
        self.files
            .remove(hide_kit::layout::desk_thread_file(&self.dir, number));
    }

    /// The wait for the bots, as handed now or newer, to be on disk.
    pub(crate) fn bots_written(&self) -> crate::latest_file::Written {
        self.files.written(self.bots.clone())
    }

    /// [`Self::remove_body`], with the wait for the file to be gone.
    pub(crate) fn remove_body_written(&self, number: u64) -> crate::latest_file::Written {
        self.files
            .remove_written(hide_kit::layout::desk_thread_file(&self.dir, number))
    }

    /// Whether the index may still be older than the one handed last.
    pub(crate) fn index_pending(&self) -> bool {
        self.files
            .pending(&hide_kit::layout::desk_threads_index(&self.dir))
    }

    /// Whether the thread's file may still be older than its body in
    /// memory, which is then kept.
    pub(crate) fn body_pending(&self, number: u64) -> bool {
        self.files
            .pending(&hide_kit::layout::desk_thread_file(&self.dir, number))
    }
}

/// Reads thread `number`'s file from `dir`, off the lock.
/// Thread `number`'s body, none when its file is not there.
pub(crate) fn read_body(dir: &Path, number: u64) -> Result<Option<ThreadBody>, String> {
    read_body_within(dir, number, BODY_READ_CAP).whole()
}

impl Within<ThreadBody> {
    /// The body, none when its file is not there, or why it was not read.
    pub(crate) fn whole(self) -> Result<Option<ThreadBody>, String> {
        match self {
            Self::Read { value, .. } => Ok(Some(value)),
            Self::Missing => Ok(None),
            Self::Over => Err(past_cap(BODY_READ_CAP)),
            Self::Failed { reason, .. } => Err(reason),
        }
    }
}

fn past_cap(cap: u64) -> String {
    format!("is past the {cap} byte cap")
}

/// A read held to what its caller can still take; `bytes` is what it cost,
/// read from disk or looked through in memory, whatever came of it.
pub(crate) enum Within<T> {
    /// Nothing is there.
    Missing,
    /// It is more than the caller can take, and no more is known of it.
    Over,
    /// `held` says another program held the file ([`Capped::Failed`]).
    Failed {
        reason: String,
        bytes: u64,
        held: bool,
    },
    Read {
        value: T,
        bytes: u64,
    },
}

/// File `path` while it takes no more than `allowed` bytes, as `decode`
/// reads it; one past `cap`, which every read of it has, has failed
/// whatever is allowed.
fn read_file_within<T>(
    path: &Path,
    cap: u64,
    allowed: u64,
    decode: impl FnOnce(&[u8]) -> Result<T, String>,
) -> Within<T> {
    match read_within(path, allowed.min(cap)) {
        Capped::Missing => Within::Missing,
        Capped::Over(length) if length <= cap => Within::Over,
        Capped::Over(_) => Within::Failed {
            reason: past_cap(cap),
            bytes: 0,
            held: false,
        },
        Capped::Failed {
            reason,
            bytes,
            held,
        } => Within::Failed {
            reason,
            bytes,
            held,
        },
        Capped::Bytes(read) => {
            let bytes = read.len() as u64;
            match decode(&read) {
                Ok(value) => Within::Read { value, bytes },
                Err(reason) => Within::Failed {
                    reason,
                    bytes,
                    held: false,
                },
            }
        }
    }
}

/// [`read_body`] while it takes no more than `allowed` bytes, the record a
/// lost one is recovered from included.
pub(crate) fn read_body_within(dir: &Path, number: u64, allowed: u64) -> Within<ThreadBody> {
    let path = hide_kit::layout::desk_thread_file(dir, number);
    match read_file_within(&path, BODY_READ_CAP, allowed, |bytes| {
        decode_body(bytes, number)
    }) {
        Within::Missing => archive::recover(dir, number, allowed),
        read => read,
    }
}

fn decode_body(bytes: &[u8], number: u64) -> Result<ThreadBody, String> {
    let file: File<ThreadBody> = serde_json::from_slice(bytes)
        .map_err(|error| format!("could not decode thread {number}: {error}"))?;
    if !matches!(file.schema_version, SCHEMA_VERSION | PAGED_BODY) {
        return Err(format!("unknown thread schema {}", file.schema_version));
    }
    let body = file.value;
    if (file.schema_version == PAGED_BODY) == body.conversation.archive.empty() {
        return Err("thread history does not match its schema".into());
    }
    body.conversation
        .archive
        .validate(&body.conversation.items)?;
    if body.number != number {
        return Err(format!("holds thread {} instead", body.number));
    }
    Ok(body)
}

impl ThreadBody {
    /// The items placed after item `item`, in the order they stand: the one
    /// rule every read on from an item follows, a page, a wait's end and a
    /// screen's merge of its pages (PRD external-connections B8). A message
    /// keeps the number it was taken with, so a number names an item and
    /// never says where it stands. One still waiting in the line has nothing
    /// after it yet; none when the thread holds no such item, never there or
    /// cut by the conversation's cap.
    pub(crate) fn placed_after(&self, item: u64) -> Option<&[DeskItem]> {
        let items = &self.conversation.items;
        match items.iter().position(|placed| placed.id() == item) {
            Some(at) => Some(&items[at + 1..]),
            None => self
                .queued
                .iter()
                .any(|message| message.id == item)
                .then_some(&[][..]),
        }
    }

    /// The message `author` sent with retry key `intent`, by its item id
    /// now: waiting in the line or in the conversation (PRD
    /// external-connections B10).
    pub(crate) fn sent_with(
        &self,
        author: &crate::model::DeskThreadOpener,
        intent: &str,
    ) -> Option<u64> {
        let keyed = |by: &crate::model::DeskThreadOpener, key: Option<&str>| {
            key == Some(intent) && by.same_writer(author)
        };
        self.queued
            .iter()
            .find(|message| keyed(&message.author, message.intent.as_deref()))
            .map(|message| message.id)
            .or_else(|| {
                self.conversation.items.iter().find_map(|item| match item {
                    DeskItem::User {
                        id,
                        author: by,
                        intent: key,
                        ..
                    } if keyed(by, key.as_deref()) => Some(*id),
                    _ => None,
                })
            })
    }

    /// Whether a reply to `line` finds room: on a paused line it goes ahead
    /// of the line alone (`once`), and each kind of waiting reply has its
    /// own cap ([`crate::model::DESK_QUEUED_MAX`]), so a full paused line
    /// never refuses the one reply that would go (review S1).
    pub(crate) fn reply_room(&self, line: &ThreadLine) -> bool {
        self.queued
            .iter()
            .filter(|message| message.once == line.paused)
            .count()
            < crate::model::DESK_QUEUED_MAX
    }

    /// The body of a thread whose file is gone (the process ended between
    /// the index's write and its body's, or the file was removed): its
    /// first post as the line keeps it, the question the line holds
    /// ([`ThreadLine::settle_ask`]), and nothing waiting, so the thread
    /// reads and takes replies again rather than answering
    /// `thread_not_found` with work it can never do.
    pub(crate) fn lost(line: &mut ThreadLine) -> Self {
        let lost = line.queued;
        line.queued = 0;
        line.paused = false;
        line.once = 0;
        line.line_since_ms = None;
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk.thread_body_lost",
            "thread": line.number,
            "queued": lost,
        }));
        let mut body = Self::from_title(line);
        line.settle_ask(&mut body);
        body
    }

    fn from_title(line: &ThreadLine) -> Self {
        let mut body = Self::centre(line);
        body.head.text.clone_from(&line.text);
        body
    }
}

/// What the folder held at the core's start.
pub(crate) struct ThreadsRestored {
    pub index: ThreadIndex,
    /// The bodies of the threads whose line needs one.
    pub bodies: BTreeMap<u64, ThreadBody>,
    /// Why the index could not be read: the threads are left for the build
    /// that can, and no post is taken.
    pub unreadable: Option<String>,
    /// The threads whose body or line the read changed: a body that was
    /// gone and was made again empty ([`ThreadBody::lost`]), or a question
    /// the read settled ([`ThreadLine::settle_ask`]). Their body and line
    /// are saved once the store is in place.
    pub rebuilt: Vec<u64>,
    /// The index an older Hide wrote, which this build writes once so it
    /// says it keeps each line's bot.
    pub marked: bool,
}

impl ThreadsRestored {
    /// No thread, for `reason`: nothing is written to the folder, which
    /// stays as it is for the build, or the start, that can read it.
    pub(crate) fn unread(reason: String) -> Self {
        Self {
            index: ThreadIndex::default(),
            bodies: BTreeMap::new(),
            unreadable: Some(reason),
            rebuilt: Vec::new(),
            marked: false,
        }
    }
}

/// Reads the folder before the lock, moving `stored`'s conversation into a
/// thread first when it holds one (D-17); `desk_file` is `desk.json`, which
/// the move writes again without it, and `backup` where its first copy is
/// kept. `first_thread` is the number the first made bot's first thread
/// could take (`bots::BotList::first_thread`), none while no bot was ever
/// made. The rooms of the turns that go on are taken over from `left` before
/// anything is settled.
pub(crate) fn restore(
    dir: &Path,
    desk_file: &Path,
    backup: &Path,
    stored: &mut Stored,
    first_thread: Option<u64>,
    left: &mut LeftRooms,
) -> ThreadsRestored {
    let index_path = hide_kit::layout::desk_threads_index(dir);
    let index = match read_capped(&index_path, INDEX_READ_CAP)
        .and_then(|bytes| bytes.map(|bytes| decode::<ThreadIndex>(&bytes)).transpose())
    {
        Ok(index) => index,
        Err(reason) => {
            crate::diagnostic!(serde_json::json!({
                "component": "desk",
                "kind": "desk.threads_unreadable",
                "message": reason,
            }));
            return ThreadsRestored::unread(reason);
        }
    };
    let found = index.is_some();
    let mut index = index.unwrap_or_default();
    if let Err(reason) = migrate(dir, desk_file, backup, stored, &mut index, found) {
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk.migration_failed",
            "message": reason,
        }));
    }
    let marked = !index.bots;
    if marked {
        recover_bots(dir, &mut index, first_thread);
    }
    name_guests(&mut index.lines);
    for line in &mut index.lines {
        left.take_over(line);
    }
    for line in &mut index.lines {
        line.fold_projects();
        line.settle_run(left);
    }
    let mut bodies = BTreeMap::new();
    let mut rebuilt = Vec::new();
    // Hide asks about a guest's cut turn in the thread it takes part in.
    let hosts: Vec<u64> = index
        .lines
        .iter()
        .filter(|line| line.turn.is_some() || left.holds(line.number))
        .filter_map(ThreadLine::host_here)
        .collect();
    for line in index.lines.iter_mut().filter(|line| {
        line.has_own_work()
            || line.reporting
            || left.holds(line.number)
            || hosts.contains(&line.number)
    }) {
        match read_body(dir, line.number) {
            Ok(Some(mut body)) => {
                let settled = line.settle_start(&mut body, left);
                // A crash may leave the last reply on disk ahead of
                // its index. Re-read it before deciding there is no work.
                if line.reporting {
                    line.summarize(&body);
                    if !line.has_own_work()
                        && !settled
                        && !left.holds(line.number)
                        && !hosts.contains(&line.number)
                    {
                        continue;
                    }
                }
                // A stop between the files' writes as a run's turn began: its
                // message still waits, so that turn never was one.
                if let Some(item) = line.run.as_ref().map(|run| run.item)
                    && body.queued.iter().any(|message| message.id == item)
                {
                    line.turn_untaken(item);
                }
                if settled {
                    rebuilt.push(line.number);
                }
                bodies.insert(line.number, body);
            }
            Ok(None) => {
                let mut body = ThreadBody::lost(line);
                line.settle_start(&mut body, left);
                bodies.insert(line.number, body);
                rebuilt.push(line.number);
            }
            Err(reason) => crate::diagnostic!(serde_json::json!({
                "component": "desk",
                "kind": "desk.thread_unreadable",
                "thread": line.number,
                "message": reason,
            })),
        }
    }
    ThreadsRestored {
        index,
        bodies,
        unreadable: None,
        rebuilt,
        marked,
    }
}

/// An older Hide that wrote the index kept a thread's first guest alone, and
/// left the seat lines of the others, and the seats of those of another
/// device. Each takes part again, as one that has read nothing yet, so no seat
/// stands that its thread does not name.
fn name_guests(lines: &mut [ThreadLine]) {
    let here = lines
        .iter()
        .filter_map(|line| Some((line.host_here()?, line.number, line.lead.clone()?)));
    let away = lines.iter().flat_map(|line| {
        let held = line.away.iter().filter(|bot| bot.seat.is_some());
        held.filter(|bot| line.lead.as_ref() != Some(&bot.id))
            .map(|bot| (line.number, away::ELSEWHERE, bot.id.clone()))
    });
    let seats: Vec<(u64, u64, String)> = here.chain(away).collect();
    for (host, seat, bot) in seats {
        let Some(line) = lines.iter_mut().find(|line| line.number == host) else {
            continue;
        };
        if line.guest_of(&bot).is_none() && line.guests().count() < talk::GUESTS_MAX {
            line.add_guest(talk::ThreadGuest {
                bot,
                line: seat,
                read: 0,
                owed: Vec::new(),
            });
        }
    }
}

/// An index an older Hide wrote leaves each line's bot out, so each line
/// from `first_thread` on that names none reads it back from its file, which
/// keeps it unless that Hide wrote the file too (PRD Hide Bot 2 B30). A line
/// whose file names no bot, or cannot be read, stays the default bot's: a
/// thread is never dropped for its bot. Before any bot was made every line
/// is the default bot's, and no file is read.
fn recover_bots(dir: &Path, index: &mut ThreadIndex, first_thread: Option<u64>) {
    index.bots = true;
    let Some(first) = first_thread else {
        return;
    };
    let mut recovered = 0u32;
    let mut stayed = 0u32;
    for line in index
        .lines
        .iter_mut()
        .filter(|line| line.bot.is_none() && line.number >= first)
    {
        match read_body(dir, line.number) {
            Ok(Some(body)) if body.bot.is_some() => {
                line.bot = body.bot;
                recovered += 1;
            }
            _ => stayed += 1,
        }
    }
    crate::diagnostic!(serde_json::json!({
        "component": "desk",
        "kind": "desk.thread_bots_recovered",
        "recovered": recovered,
        "default": stayed,
    }));
}

/// Moves `stored`'s conversation and waiting messages into a new thread:
/// thread 1 on the first start, one more thread when an older Hide wrote a
/// conversation since (an index already there). The same conversation the
/// mark names, left in `desk.json` by a process that ended between the
/// index's write and its own, only has `desk.json` written again.
fn migrate(
    dir: &Path,
    desk_file: &Path,
    backup: &Path,
    stored: &mut Stored,
    index: &mut ThreadIndex,
    found: bool,
) -> Result<(), String> {
    if stored.conversation.items.is_empty() && stored.queued.is_empty() {
        return Ok(());
    }
    let mark = ThreadsMigrated::of(stored);
    if index.migrated.as_ref() != Some(&mark) {
        if let Some(bytes) = read_capped(desk_file, BODY_READ_CAP)? {
            keep_first_copy(backup, &bytes)?;
        }
        if found {
            crate::diagnostic!(serde_json::json!({
                "component": "desk",
                "kind": "desk.migrated_again",
                "items": mark.items,
                "queued": mark.queued.len(),
            }));
        }
        let (line, body) = earlier_thread(index.next_number, stored);
        hide_platform::fs::private::create_dir_all(dir)
            .map_err(|error| format!("the thread folder could not be made: {error}"))?;
        write(
            &hide_kit::layout::desk_thread_file(dir, body.number),
            &ThreadFile::Body(Box::new(body)),
        )?;
        index.next_number += 1;
        index.lines.push(line);
        index.migrated = Some(mark);
        write(
            &hide_kit::layout::desk_threads_index(dir),
            &ThreadFile::index(index.clone()),
        )?;
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk.thread_created",
            "thread": index.next_number - 1,
            "from": "desk_store",
        }));
    }
    // `desk.json` keeps everything but what moved; its conversation is
    // written whole and empty, since an older Hide reads no store whose
    // conversation lacks a field.
    stored.conversation = Conversation::default();
    stored.queued.clear();
    stored.queued_paused = false;
    stored.sessions.clear();
    let bytes = super::encode(stored)?;
    hide_platform::fs::atomic::write_file(desk_file, &bytes, hide_platform::fs::Access::Private)
        .map(|_| ())
        .map_err(|error| format!("desk.json could not be written: {error}"))
}

/// The thread `stored`'s conversation becomes: titled [`EARLIER_TITLE`],
/// every item and waiting message kept, its agent the one Desk chose, else
/// the last that replied, else the default (D-17), and read already, so an
/// upgrade lights no dot.
fn earlier_thread(number: u64, stored: &Stored) -> (ThreadLine, ThreadBody) {
    let items = &stored.conversation.items;
    let replied = items.iter().rev().find_map(|item| match item {
        DeskItem::Reply { agent, .. } => Some(*agent),
        _ => None,
    });
    let agent = stored
        .selection
        .agent
        .or(replied)
        .or(stored.settings.default_agent);
    let chosen = agent.is_some() && agent == stored.selection.agent;
    let at_ms = items
        .iter()
        .find_map(|item| match item {
            DeskItem::User { at_ms, .. } | DeskItem::Reply { at_ms, .. } => Some(*at_ms),
            _ => None,
        })
        .or(stored.queued.first().map(|message| message.at_ms))
        .unwrap_or_else(crate::links::now_ms);
    let spawned = items
        .iter()
        .filter_map(|item| match item {
            DeskItem::Job { job_id, .. } => Some(job_id.clone()),
            _ => None,
        })
        .map(|intent| {
            let at_ms = stored
                .marks
                .iter()
                .find(|mark| mark.intent == intent)
                .map_or(at_ms, |mark| mark.changed_at_ms);
            ThreadSpawned {
                intent,
                at_ms,
                session: None,
                project: None,
            }
        })
        .collect::<Vec<_>>();
    let body = ThreadBody {
        number,
        bot: None,
        head: ThreadHead {
            item: 0,
            text: EARLIER_TITLE.to_owned(),
            mentions: Vec::new(),
            attachments: Vec::new(),
            at_ms,
        },
        conversation: stored.conversation.clone(),
        queued: stored.queued.clone(),
        settled_ask: 0,
        heard: Vec::new(),
        turn: None,
        given: Default::default(),
    };
    let mut line = ThreadLine {
        number,
        model: chosen.then(|| stored.selection.model.clone()).flatten(),
        effort: chosen.then(|| stored.selection.effort.clone()).flatten(),
        session: agent.and_then(|agent| {
            stored
                .sessions
                .iter()
                .find(|(stored, _)| *stored == agent)
                .map(|(_, session)| session.clone())
        }),
        spawned: keep_spawned(spawned),
        paused: stored.queued_paused,
        ..ThreadLine::new(at_ms, agent, EARLIER_TITLE, &[])
    };
    line.summarize(&body);
    line.seen = line.last_reply.unwrap_or(0);
    (line, body)
}

fn is_zero_u64(value: &u64) -> bool {
    *value == 0
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// The newest [`MAX_SPAWNED`] of a thread's sessions.
fn keep_spawned(mut spawned: Vec<ThreadSpawned>) -> Vec<ThreadSpawned> {
    let excess = spawned.len().saturating_sub(MAX_SPAWNED);
    spawned.drain(..excess);
    spawned
}

fn write(path: &Path, file: &ThreadFile) -> Result<(), String> {
    archive::companions(path, Some(file))?;
    let bytes = encode(file)?;
    hide_platform::fs::atomic::write_file(path, &bytes, hide_platform::fs::Access::Private)
        .map(|_| archive::committed(file))
        .map_err(|error| format!("{} could not be written: {error}", path.display()))
}

/// Removes thread files no line names: a body written before an index that
/// never landed, or one a sweep's removal did not reach.
/// An older host can remove a bot without knowing its conversation.
/// Keep rooms by bot identity and return the ones a body write may
/// have committed before the corresponding index write.
fn sweep_orphans(
    dir: &Path,
    index: &ThreadIndex,
    bots: &super::bots::BotList,
) -> Result<std::collections::BTreeSet<u64>, String> {
    use hide_kit::layout;
    let mut rooms = std::collections::BTreeSet::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(rooms),
        Err(e) => return Err(e.to_string()),
    };
    let posts: std::collections::BTreeSet<_> = index.lines.iter().map(|line| line.number).collect();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let Some((stem, ext @ ("parts" | "json"))) = name.to_str().and_then(|s| s.rsplit_once('.'))
        else {
            continue;
        };
        let Some(number) = layout::desk_thread_number(stem) else {
            continue;
        };
        if let Some(id) = number.checked_sub(layout::DESK_CONVERSATION_BASE) {
            if id == 0 || bots.get(&super::bots::made_id(id)).is_some() {
                rooms.insert(number);
                continue;
            }
            if id >= bots.next_id {
                continue;
            }
        } else if posts.contains(&number) {
            continue;
        }
        if ext == "parts" {
            if let Err(reason) = archive::remove(dir, number) {
                crate::diagnostic!(
                    serde_json::json!({"component":"desk", "kind":"desk.history_removal_failed","thread":number,"message":reason})
                );
            }
            continue;
        }
        let removed = std::fs::remove_file(entry.path());
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk.thread_orphan_removed",
            "thread": number,
            "removed": removed.is_ok(),
        }));
    }
    Ok(rooms)
}

pub(super) mod rooms;
#[cfg(test)]
mod tests;

impl ThreadLine {
    pub(crate) fn centre(
        bot: Option<String>,
        name: &str,
        own: crate::model::DeskSelection,
        at_ms: u64,
    ) -> Self {
        Self {
            bot,
            source: Some(crate::model::DeskThreadSource::Conversation),
            model: own.model,
            effort: own.effort,
            profile: own.profile,
            ..Self::new(at_ms, own.agent, name, &[])
        }
    }
}

impl ThreadBody {
    pub(crate) fn centre(line: &ThreadLine) -> Self {
        Self {
            number: line.number,
            bot: line.bot.clone(),
            head: ThreadHead {
                item: 0,
                text: String::new(),
                mentions: Vec::new(),
                attachments: Vec::new(),
                at_ms: line.at_ms,
            },
            conversation: Default::default(),
            queued: Vec::new(),
            settled_ask: 0,
            heard: Vec::new(),
            turn: None,
            given: Default::default(),
        }
    }

    /// When the operator last wrote in it themselves, of the messages the
    /// body holds.
    pub(crate) fn operator_at(&self) -> Option<u64> {
        let waiting = self.queued.iter().map(|one| (&one.author, one.at_ms));
        let said = self
            .conversation
            .items
            .iter()
            .filter_map(|item| match item {
                DeskItem::User { author, at_ms, .. } => Some((author, *at_ms)),
                _ => None,
            });
        waiting
            .chain(said)
            .filter(|(author, _)| author.is_plain_operator())
            .map(|(_, at_ms)| at_ms)
            .max()
    }

    pub(crate) fn place(&mut self, head: &ThreadHead, line: &ThreadLine) -> u64 {
        // The body may have landed just before an interrupted index write.
        // Retrying that post completes its link at the original item.
        if line.origin.is_none()
            && let Some(key) = line.intent.as_deref()
            && let Some(item) = self.sent_with(&line.opener, key)
        {
            return item;
        }
        let id = self.conversation.next_id();
        self.conversation.push(DeskItem::User {
            id,
            text: head.text.clone(),
            at_ms: head.at_ms,
            mentions: head.mentions.clone(),
            attachments: head.attachments.clone(),
            author: line.opener.clone(),
            intent: line.intent.clone(),
            spoken: false,
            call: None,
        });
        id
    }
}

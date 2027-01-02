//! What a phone reads of one Hide Bot thread (PRD Hide Bot 2 B36, B37, B40,
//! B46, B49), and an outside bot connection through the relay too
//! (mission-157): the page, the list and the older rows `desk_thread_call`
//! answers a window, read through private `Deserialize` copies that are the
//! whitelist of what of a thread leaves this Mac.
//! A page keeps the words a thread shows (the operator's posts, the bot's
//! replies and progress with the sessions and missions they name, a session's letters, what
//! the bot answered in a session's prompt, the bot's question card, a
//! session it started, a notice) and drops every path, file but its name,
//! tool call, letter body, session record and output; the phone opens no
//! session from a thread (B40), so a session is its name and mark alone.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::bots::{PhoneBotAskKind, PhoneThreadRow, phone_ask_kind, phone_limit};
use super::{LIST_BUDGET, wire_len};
use crate::agent_state::RowMark;
use crate::model::{
    DeskApprovalState, DeskAskAnswer, DeskAutomationMention, DeskCardKind, DeskContextUsage,
    DeskLimit, DeskMention, DeskMentionKind, DeskMissionMention, DeskNotice, DeskReplyEnd,
    DeskReplyState, DeskSelection, DeskThreadAskKind, DeskThreadRow, ThreadChoice,
};
use hide_desk::AdapterId;

/// The longest command an approval line shows once it is answered or closed,
/// in characters. One that waits is shown as a message is ([`TEXT_CHARS`]),
/// with a mark when it was cut: a phone answers it, and a person allows only
/// what they can read.
const COMMAND_CHARS: usize = 200;

/// The characters a queued post keeps when the queue alone passes the
/// frame's budget: its start, followed by `…`.
const QUEUED_CHARS: usize = 200;

/// A page of a thread as the phone draws it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneThreadPage {
    pub row: PhoneThreadRow,
    pub head: PhoneThreadHead,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<PhoneThreadHead>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub threads: Vec<PhoneThreadRow>,
    #[serde(skip_serializing_if = "is_false")]
    pub threads_more: bool,
    /// Oldest first.
    pub items: Vec<PhoneItem>,
    /// Older items exist before `items` (the core's, or the phone frame's
    /// budget left them out).
    pub more: bool,
    /// A forward read continues after its last item.
    #[serde(skip_serializing_if = "is_false")]
    pub newer: bool,
    /// The replies waiting their turn, with their writer and words.
    pub queued: Vec<PhoneQueued>,
    /// How many of `queued` were cut to their start (`…`) to fit the
    /// phone's frame: every queued reply is listed, some not whole. Not
    /// `more`, which says older items of the thread exist.
    #[serde(skip_serializing_if = "is_zero")]
    pub queued_cut: usize,
    /// How full the thread's session context is, as its agent last told
    /// it, which the reply box draws as the desktop's does; absent while
    /// unknown, and from a computer whose page carries none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<DeskContextUsage>,
    /// The thread's agent, model, effort and profile, the desktop page's
    /// own (`DeskThreadPage`), which the phone's reply box draws in the
    /// desktop's agent bar, its agent fixed (D-10, mission-135). An
    /// addition an older phone page reads past.
    pub selection: DeskSelection,
    /// Another agent chosen for the thread that its next turn opens, the
    /// desktop page's own (`DeskThreadPage::switch`, mission-163), which the
    /// bar shows in place of `selection`. Absent while none waits, so an
    /// older phone reads past it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub switch: Option<DeskSelection>,
    /// The model and the effort the bar shows, each with where it came from,
    /// the desktop page's own (`DeskThreadPage::choice`): what was picked,
    /// else what the thread's session ran with. Absent where neither says,
    /// so an older phone reads past it.
    #[serde(skip_serializing_if = "ThreadChoice::is_empty")]
    pub choice: ThreadChoice,
    /// What the thread asks, read or not, until it is answered or folded
    /// (`DeskThreadPage::question`): the 확인할 것 of the tray over its box,
    /// as the desktop's tray reads it; the pane of a session it names stays
    /// on the Mac. Absent while none stands, so an older phone reads past it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question: Option<PhoneThreadQuestion>,
    /// The question the thread holds while `question` is another ask before
    /// it (`DeskThreadPage::held_question`), the tray's second line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held_question: Option<PhoneThreadQuestion>,
    /// `×` folds `question` (`DeskThreadPage::question_folds`); `held_question`
    /// always folds. Absent from an older computer, which folds nothing.
    #[serde(skip_serializing_if = "is_false")]
    pub question_folds: bool,
    /// The question cards on this page the operator folded
    /// (`DeskThreadPage::folded_asks`), each drawn as its `다시 보기` line.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub folded_asks: Vec<u64>,
}

/// A thread's question as the phone is sent it: its id, since when it
/// asks and its words (`PhoneBotAskKind`, as the bot's 내 차례 line).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneThreadQuestion {
    pub id: String,
    pub since_unix_ms: u64,
    pub ask: PhoneBotAskKind,
}

/// The page's question as the core writes it (`DeskThreadPage::question`),
/// read only as far as the phone shows it, its words through the one
/// mapping a 내 차례 line takes (`phone_ask_kind`).
#[derive(Deserialize)]
struct QuestionIn {
    id: String,
    since_unix_ms: u64,
    ask: DeskThreadAskKind,
}

impl From<QuestionIn> for PhoneThreadQuestion {
    fn from(question: QuestionIn) -> Self {
        Self {
            id: question.id,
            since_unix_ms: question.since_unix_ms,
            ask: phone_ask_kind(&question.ask),
        }
    }
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// The most characters one post or reply keeps on the phone, the agent
/// conversation's own limit; past it the text is cut and marked
/// `truncated`, so the newest item always fits a frame beside the head.
const TEXT_CHARS: usize = hide_session::thread::TEXT_LIMIT_CHARS;

/// `text` within [`TEXT_CHARS`], and whether it was cut.
fn capped(text: String) -> (String, bool) {
    match text.char_indices().nth(TEXT_CHARS) {
        Some((end, _)) => (text[..end].to_owned(), true),
        None => (text, false),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneThreadHead {
    #[serde(skip_serializing_if = "is_false")]
    pub is_start: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<crate::model::DeskThreadOpener>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<Option<AdapterId>>,
    pub item: u64,
    pub text: String,
    /// `text` was cut at [`TEXT_CHARS`].
    #[serde(skip_serializing_if = "is_false")]
    pub truncated: bool,
    pub mentions: Vec<PhoneMention>,
    pub files: Vec<PhoneFile>,
    pub at_unix_ms: u64,
}

/// A file the operator sent with a message: the name it had, and the name
/// Hide kept it under when it has that shape (`stored`, the desktop's
/// `SentAttachment::stored`), by which the phone reads a picture back
/// (`still_open` with `sent`); the folder it is kept in stays on the Mac.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneFile {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stored: Option<String>,
}

impl From<FileIn> for PhoneFile {
    fn from(file: FileIn) -> Self {
        let last = file.path.rsplit(['/', '\\']).next().unwrap_or_default();
        let stored = hide_node_link::attachments::sent_name(last).then(|| last.to_owned());
        Self {
            name: file.name,
            stored,
        }
    }
}

/// A chip in the operator's words: its kind and name, the token in the
/// words being `@<name>`; a project's path or a session's pane stays on the
/// Mac.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneMention {
    pub kind: DeskMentionKind,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneQueued {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
    pub id: u64,
    pub text: String,
    /// Spoken in talk mode, as its post will be (`PhoneItem::User::spoken`).
    #[serde(skip_serializing_if = "is_false")]
    pub spoken: bool,
    /// `지금 전달` gives it to the turn that runs, the desktop page's own
    /// (`DeskWaitingMessage`), as the two below.
    #[serde(skip_serializing_if = "is_false")]
    pub deliverable: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub delivering: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneProgress {
    text: String,
    /// The next conversation item on the rail, if one follows these words.
    #[serde(skip_serializing_if = "Option::is_none")]
    before: Option<u64>,
}

/// A session a line names: its name, its agent and its mark now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhoneSession {
    pub pane_id: String,
    pub name: String,
    #[serde(default)]
    pub agent_kind: Option<String>,
    #[serde(default)]
    pub mark: Option<RowMark>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PhoneItem {
    User {
        #[serde(skip_serializing_if = "Option::is_none")]
        author: Option<crate::model::DeskThreadOpener>,
        id: u64,
        text: String,
        /// `text` was cut at [`TEXT_CHARS`].
        #[serde(skip_serializing_if = "is_false")]
        truncated: bool,
        at_ms: u64,
        mentions: Vec<PhoneMention>,
        files: Vec<PhoneFile>,
        /// The outside connection that wrote it, by its name then (PRD
        /// external-connections B11, B38), which the phone names it under;
        /// absent for the operator's and an older phone reads past it.
        #[serde(skip_serializing_if = "Option::is_none")]
        connection: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        /// Spoken in talk mode (`DeskItem::User::spoken`), which the phone
        /// marks with 🎤 as the desktop does; absent for a typed message,
        /// and an older phone reads past it.
        #[serde(skip_serializing_if = "is_false")]
        spoken: bool,
        /// A bot's call: the bot it woke and its place in the talk (PRD
        /// bot-to-bot-talk 3); absent otherwise, and an older phone reads
        /// past it.
        #[serde(skip_serializing_if = "Option::is_none")]
        call: Option<crate::model::DeskCall>,
    },
    /// The bot's reply: its words with `@session(<pane> <name>)` and
    /// `@mission(<id> <title>)` as the core read them.
    Reply {
        id: u64,
        agent: AdapterId,
        text: String,
        /// `text` was cut at [`TEXT_CHARS`].
        #[serde(skip_serializing_if = "is_false")]
        truncated: bool,
        at_ms: u64,
        state: DeskReplyState,
        sessions: Vec<PhoneSession>,
        missions: Vec<DeskMissionMention>,
        /// The automations it names as `@automation(<id> <name>)` (PRD
        /// bot-automation B7, B20); none from a Mac before them.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        automations: Vec<DeskAutomationMention>,
        /// The automation drafts it carries (round-3 카드), which the phone
        /// registers as the desktop does; none from a Mac before them.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        automation_drafts: Vec<crate::automations::DraftCard>,
        /// The threads whose results it tells
        /// (`DeskItem::Reply::told_threads`), whose names head it; none
        /// from a Mac before them, and a phone before them reads past it.
        #[serde(rename = "automation_threads", skip_serializing_if = "Vec::is_empty")]
        told_threads: Vec<u64>,
        /// The bot automations its agent changed in its turn (round-3 정한
        /// 것 3), whose cards stand under it; none from a Mac before them.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        changed_automations: Vec<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        progress: Vec<PhoneProgress>,
        /// The oldest progress blocks were left out to fit the phone frame.
        #[serde(skip_serializing_if = "is_false")]
        progress_cut: bool,
        /// Present for a reply without closing words.
        #[serde(skip_serializing_if = "Option::is_none")]
        command_finished: Option<bool>,
        /// Why a stopped reply ended and how long it worked, the end line
        /// the phone draws under it (mission-132); none from a Mac before.
        #[serde(skip_serializing_if = "Option::is_none")]
        end: Option<DeskReplyEnd>,
        /// The guest bot that wrote it, whose face it wears (PRD
        /// bot-to-bot-talk 3); absent for the thread's own lead.
        #[serde(skip_serializing_if = "Option::is_none")]
        bot: Option<String>,
    },
    /// A letter a session the thread started sent it (B16).
    Letter {
        #[serde(skip_serializing_if = "Option::is_none")]
        thread: Option<u64>,
        id: u64,
        name: String,
        letter_kind: String,
        line: String,
        at_ms: u64,
        agent_kind: Option<String>,
    },
    /// A letter the bot handed a running session.
    Handed {
        #[serde(skip_serializing_if = "Option::is_none")]
        thread: Option<u64>,
        id: u64,
        name: String,
        letter_kind: String,
        line: String,
        agent_kind: Option<String>,
    },
    /// What the bot typed or pressed in a session's prompt (B17): `sent`
    /// the text and keys a phone older than `answer` draws, `answer` what
    /// the send did and `words` the text it typed, as the desktop's line.
    Answered {
        id: u64,
        name: String,
        sent: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        answer: Option<crate::model::DeskAnswered>,
        #[serde(skip_serializing_if = "Option::is_none")]
        words: Option<String>,
        at_ms: u64,
    },
    /// Hide's line for a session the thread started that ended its turn
    /// without a word to the thread (`DeskItem::SessionEnd`), by its name.
    SessionEnd {
        id: u64,
        name: String,
        end: crate::model::SessionEnd,
        at_ms: u64,
    },
    /// The operator's answer to a mission the thread records, where it was
    /// given (`DeskItem::MissionAnswer`, mission-149): the mission, its
    /// question, the answer and the option pressed, and the question's key,
    /// under which the mission's own answer says where it is.
    MissionAnswer {
        id: u64,
        mission: String,
        question: String,
        answer: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        option: Option<u8>,
        key: u64,
        at_ms: u64,
    },
    /// The bot asks the operator (B18, B46).
    Ask {
        id: u64,
        question: String,
        choices: Vec<String>,
        /// The session it is about, by name.
        session: Option<String>,
        at_ms: u64,
        answer: Option<DeskAskAnswer>,
        replaced: bool,
        /// Hide asks it for a step in another app (`DeskItem::Ask::screen`):
        /// its card draws what goes with the step apart from its line.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        screen: bool,
        /// The bot that asks when it is not the thread's lead, or whose
        /// work Hide asks about (`DeskItem::Ask::bot`, `lost`); absent
        /// otherwise, and an older phone reads past both.
        #[serde(skip_serializing_if = "Option::is_none")]
        bot: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        lost: Option<crate::model::DeskLostWork>,
    },
    /// A request of the bot's own agent, which a phone answers as the Mac
    /// does (`bot_thread` `approval`) on a computer whose hello says
    /// `bot_approval`.
    Approval {
        id: u64,
        card: DeskCardKind,
        command: String,
        /// `command`, `folder`, `reason` or a line of `runs` or `plan_runs`
        /// was cut; on a waiting card alone.
        #[serde(skip_serializing_if = "is_false")]
        truncated: bool,
        state: DeskApprovalState,
        /// The agent's own options while it waits, and what else the card
        /// says then: the folder, the reason and the command lines it would
        /// have Hide run; absent once it is answered or closed.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        options: Vec<crate::model::DeskOption>,
        #[serde(skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        runs: Vec<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        plan_runs: Vec<String>,
        /// The kind of the option pressed, the agent's own name for it and
        /// the line written with a refusal; absent while it waits.
        #[serde(skip_serializing_if = "Option::is_none")]
        chosen: Option<crate::model::DeskOptionKind>,
        #[serde(skip_serializing_if = "Option::is_none")]
        answer: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        refusal: Option<String>,
        /// The bot of another device whose agent asks
        /// (`DeskItem::Approval::bot`); absent otherwise.
        #[serde(skip_serializing_if = "Option::is_none")]
        bot: Option<String>,
    },
    Notice {
        id: u64,
        notice: DeskNotice,
        agent: Option<AdapterId>,
        /// The guest bot's id on `guest_joined`, `guest_left`, `seats_full`
        /// and `bot_held`, which the phone names as the desktop does (PRD
        /// bot-to-bot-talk 3); no other notice's detail, which can hold a
        /// path, leaves the Mac. An older phone reads past it.
        #[serde(skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        /// The bot of another device a message never reached, on
        /// `bot_refused`, whose `detail` is the code (PRD bot-other-device);
        /// absent on every other notice.
        #[serde(skip_serializing_if = "Option::is_none")]
        bot: Option<String>,
        /// The usage limit a `turn_failed` ran into (`DeskLimit`); an older
        /// phone reads past it.
        #[serde(skip_serializing_if = "Option::is_none")]
        limit: Option<DeskLimit>,
    },
    /// Another agent went on with a conversation or a thread whose own was
    /// blocked (`DeskItem::Profile` naming one), which is `agent`. A phone
    /// before it passes the line by, as it does a model's change.
    Switched { id: u64, agent: AdapterId },
    /// The room's new topic began here (`새 주제로 시작`, mission-163), the
    /// divider the desktop draws. A phone before it passes the line by.
    Topic { id: u64, at_ms: u64 },
    /// A session the thread started, as its card names it; none once the
    /// page carries no card for it.
    Job {
        id: u64,
        title: Option<String>,
        agent_kind: Option<String>,
        mark: Option<RowMark>,
    },
}

/// The page's own shape, read only as far as the phone needs it.
#[derive(Deserialize)]
struct PageIn {
    row: DeskThreadRow,
    head: HeadIn,
    start: Option<HeadIn>,
    #[serde(default)]
    threads: Vec<DeskThreadRow>,
    #[serde(default)]
    threads_more: bool,
    items: Vec<ItemIn>,
    more: bool,
    #[serde(default)]
    newer: bool,
    #[serde(default)]
    queued: Vec<QueuedIn>,
    #[serde(default)]
    spawned: Vec<SpawnedIn>,
    #[serde(default)]
    cards: Vec<CardIn>,
    #[serde(default)]
    context: Option<DeskContextUsage>,
    #[serde(default)]
    agent: Option<AdapterId>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    effort: Option<String>,
    #[serde(default)]
    profile: Option<String>,
    #[serde(default)]
    choice: ThreadChoice,
    #[serde(default)]
    switch: Option<DeskSelection>,
    #[serde(default)]
    question: Option<QuestionIn>,
    #[serde(default)]
    held_question: Option<QuestionIn>,
    #[serde(default)]
    question_folds: bool,
    #[serde(default)]
    folded_asks: Vec<u64>,
}

#[derive(Deserialize)]
struct HeadIn {
    #[serde(default)]
    is_start: bool,
    author: Option<crate::model::DeskThreadOpener>,
    agent: Option<AdapterId>,
    item: u64,
    text: String,
    #[serde(default)]
    mentions: Vec<DeskMention>,
    #[serde(default)]
    attachments: Vec<FileIn>,
    at_unix_ms: u64,
}

#[derive(Deserialize)]
struct FileIn {
    name: String,
    #[serde(default)]
    path: String,
}

#[derive(Deserialize)]
struct QueuedIn {
    #[serde(default)]
    author: crate::model::DeskThreadOpener,
    id: u64,
    text: String,
    #[serde(default)]
    mentions: Vec<DeskMention>,
    #[serde(default)]
    spoken: bool,
    #[serde(default)]
    deliverable: bool,
    #[serde(default)]
    delivering: bool,
    #[serde(default)]
    failure: Option<String>,
}

#[derive(Deserialize)]
struct SpawnedIn {
    job_id: String,
    card: Option<CardIn>,
}

#[derive(Clone, Deserialize)]
struct CardIn {
    id: String,
    title: String,
    agent_kind: Option<String>,
    mark: Option<RowMark>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ReplyLineIn {
    Item {
        id: u64,
    },
    Tool {
        call: Value,
    },
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ItemIn {
    User {
        id: u64,
        text: String,
        at_ms: u64,
        #[serde(default)]
        mentions: Vec<DeskMention>,
        #[serde(default)]
        attachments: Vec<FileIn>,
        #[serde(default)]
        author: crate::model::DeskThreadOpener,
        #[serde(default)]
        spoken: bool,
        #[serde(default)]
        call: Option<crate::model::DeskCall>,
    },
    Reply {
        id: u64,
        agent: AdapterId,
        text: String,
        at_ms: u64,
        state: DeskReplyState,
        #[serde(default)]
        mentions: Vec<PhoneSession>,
        #[serde(default)]
        missions: Vec<DeskMissionMention>,
        #[serde(default)]
        automations: Vec<DeskAutomationMention>,
        #[serde(default)]
        automation_drafts: Vec<crate::automations::DraftCard>,
        #[serde(default, rename = "automation_threads")]
        told_threads: Vec<u64>,
        #[serde(default)]
        changed_automations: Vec<String>,
        #[serde(default)]
        lines: Vec<ReplyLineIn>,
        #[serde(default)]
        lines_cut: u32,
        #[serde(default)]
        end: Option<DeskReplyEnd>,
        #[serde(default)]
        bot: Option<String>,
    },
    Letter {
        thread: Option<u64>,
        id: u64,
        name: String,
        letter_kind: String,
        line: String,
        at_ms: u64,
        #[serde(default)]
        agent_kind: Option<String>,
    },
    Handed {
        thread: Option<u64>,
        id: u64,
        name: String,
        #[serde(default)]
        letter_kind: String,
        #[serde(default)]
        line: String,
        #[serde(default)]
        agent_kind: Option<String>,
    },
    Answered {
        id: u64,
        name: String,
        sent: String,
        #[serde(default)]
        answer: Option<crate::model::DeskAnswered>,
        #[serde(default)]
        words: Option<String>,
        at_ms: u64,
    },
    SessionEnd {
        id: u64,
        name: String,
        end: crate::model::SessionEnd,
        at_ms: u64,
    },
    MissionAnswer {
        id: u64,
        mission: String,
        question: String,
        answer: String,
        #[serde(default)]
        option: Option<u8>,
        key: u64,
        at_ms: u64,
    },
    Ask {
        id: u64,
        question: String,
        #[serde(default)]
        choices: Vec<String>,
        #[serde(default)]
        session: Option<FileIn>,
        at_ms: u64,
        #[serde(default)]
        answer: Option<DeskAskAnswer>,
        #[serde(default)]
        replaced: bool,
        #[serde(default)]
        screen: Option<String>,
        #[serde(default)]
        bot: Option<String>,
        #[serde(default)]
        lost: Option<crate::model::DeskLostWork>,
    },
    Approval {
        id: u64,
        card: DeskCardKind,
        command: String,
        state: DeskApprovalState,
        #[serde(default)]
        folder: Option<String>,
        #[serde(default)]
        reason: Option<String>,
        #[serde(default)]
        runs: Vec<String>,
        #[serde(default)]
        plan_runs: Vec<String>,
        #[serde(default)]
        options: Vec<crate::model::DeskOption>,
        #[serde(default)]
        chosen: Option<crate::model::DeskOptionKind>,
        #[serde(default)]
        answer: Option<String>,
        #[serde(default)]
        refusal: Option<String>,
        #[serde(default)]
        bot: Option<String>,
    },
    Notice {
        id: u64,
        notice: DeskNotice,
        agent: Option<AdapterId>,
        #[serde(default)]
        detail: Option<String>,
        #[serde(default)]
        bot: Option<String>,
        #[serde(default)]
        limit: Option<DeskLimit>,
    },
    Job {
        id: u64,
        job_id: String,
    },
    Profile {
        id: u64,
        #[serde(default)]
        agent: Option<AdapterId>,
    },
    Topic {
        id: u64,
        at_ms: u64,
    },
    /// A kind the phone does not draw (a model change) or one a later core
    /// adds.
    #[serde(other)]
    Other,
}

impl PhoneThreadPage {
    /// The phone's page from a `read` answer; an answer that is not a page
    /// is refused, never drawn half.
    pub fn of_wire(page: Value) -> Result<Self, serde_json::Error> {
        Self::project(page, false)
    }

    /// Keep the edge next to the requested item when fitting a relay frame.
    pub fn project(page: Value, forward: bool) -> Result<Self, serde_json::Error> {
        let page: PageIn = serde_json::from_value(page)?;
        let cards: Vec<CardIn> = page
            .cards
            .into_iter()
            .chain(page.spawned.into_iter().filter_map(|spawned| {
                spawned.card.map(|card| CardIn {
                    id: spawned.job_id,
                    ..card
                })
            }))
            .collect();
        let mut items: Vec<PhoneItem> = page
            .items
            .into_iter()
            .filter_map(|item| phone_item(item, &cards))
            .collect();
        if forward {
            items.reverse();
        }
        let message = |head: HeadIn, start: bool| {
            let (text, truncated) = capped(plain_mentions(&head.text, &head.mentions));
            PhoneThreadHead {
                is_start: head.is_start,
                author: head.author,
                agent: start.then_some(head.agent),
                item: head.item,
                text,
                truncated,
                mentions: phone_mentions(&head.mentions),
                files: head.attachments.into_iter().map(PhoneFile::from).collect(),
                at_unix_ms: head.at_unix_ms,
            }
        };
        let rows = page.threads;
        let mut page = Self {
            row: PhoneThreadRow::of(&page.row),
            head: message(page.head, false),
            start: page.start.map(|head| message(head, true)),
            threads: Vec::new(),
            threads_more: page.threads_more,
            items: Vec::new(),
            more: page.more,
            newer: forward && page.newer,
            queued: page
                .queued
                .into_iter()
                .map(|queued| PhoneQueued {
                    id: queued.id,
                    from: queued.author.program().map(str::to_owned),
                    connection: queued.author.connection_name().map(str::to_owned),
                    text: plain_mentions(&queued.text, &queued.mentions),
                    spoken: queued.spoken,
                    deliverable: queued.deliverable,
                    delivering: queued.delivering,
                    failure: queued.failure.clone(),
                })
                .collect(),
            queued_cut: 0,
            context: page.context,
            selection: DeskSelection {
                agent: page.agent,
                model: page.model,
                effort: page.effort,
                profile: page.profile,
            },
            switch: page.switch,
            choice: page.choice,
            question: page.question.map(PhoneThreadQuestion::from),
            held_question: page.held_question.map(PhoneThreadQuestion::from),
            question_folds: page.question_folds,
            folded_asks: page.folded_asks,
        };
        // Queued posts the phone shows whole until they and the newest item
        // pass the budget: then each is cut to its start, the oldest first,
        // until they fit beside it, so the newest item and the page's cursor
        // (its first item) always reach the phone. A cut that would not
        // shorten a post's JSON (a short post in one-byte characters) leaves
        // it whole.
        if let Some(start) = &mut page.start {
            start.truncated |= cut_to(&mut start.text, LIST_BUDGET / 4);
        }
        let newest = items.last().map_or(0, |item| wire_len(item) + 1);
        let mut over = (wire_len(&page) + newest).saturating_sub(LIST_BUDGET);
        for queued in page.queued.iter_mut() {
            if over == 0 {
                break;
            }
            if queued.text.chars().count() <= QUEUED_CHARS {
                continue;
            }
            let cut: String = queued
                .text
                .chars()
                .take(QUEUED_CHARS)
                .chain(['…'])
                .collect();
            let (whole, now) = (wire_len(&queued.text), wire_len(&cut));
            if now < whole {
                queued.text = cut;
                page.queued_cut += 1;
                over = over.saturating_sub(whole - now);
            }
        }
        // Past the frame's budget the oldest items go first, and the page
        // says older ones exist, so the newest words always reach the phone.
        let mut total = wire_len(&page);
        let keep = items
            .iter()
            .rev()
            .take_while(|item| {
                total += wire_len(item) + 1;
                total <= LIST_BUDGET
            })
            .count();
        if keep < items.len() {
            if forward {
                page.newer = true;
            } else {
                page.more = true;
            }
            let mut kept = items.split_off(items.len() - keep);
            if kept.is_empty()
                && let Some(newest) = items.pop()
            {
                kept.push(page.share_room(newest));
            }
            items = kept;
        }
        if forward {
            items.reverse();
        }
        page.items = items;
        // A clipped message takes its lines with it. A line too large
        // for this frame is still available on the list.
        let mut left = LIST_BUDGET.saturating_sub(wire_len(&page) + 40);
        // A row comes with the message it starts from, or with a reply
        // kept here that tells its result.
        for row in rows {
            let started_here = row.origin.is_some_and(|origin| {
                page.items.iter().any(|item| {
                    matches!(item, PhoneItem::User { id, .. } | PhoneItem::Reply { id, .. } if *id == origin.item)
                })
            });
            let told_here = page.items.iter().any(|item| {
                matches!(item, PhoneItem::Reply { told_threads, .. } if told_threads.contains(&row.number))
            });
            if !started_here && !told_here {
                continue;
            }
            let row = PhoneThreadRow::of(&row);
            let cost = wire_len(&row) + 1;
            if cost > left {
                page.threads_more = true;
                break;
            }
            left -= cost;
            page.threads.push(row);
        }
        Ok(page)
    }

    /// The newest item, with its words and the head's cut to share the room
    /// the rest of the page leaves, the head's to at most half: at the text
    /// limit in many-byte characters, or beside long mention lists, the two
    /// can pass one frame together. The page still carries the newest item
    /// and the cursor before it, and each cut text says so. Lists that pass
    /// the frame by themselves are left to the frame's refusal (`too_large`).
    fn share_room(&mut self, mut newest: PhoneItem) -> PhoneItem {
        let head = std::mem::take(&mut self.head.text);
        let words = newest.words().map(|(text, _)| std::mem::take(text));
        let progress = match &mut newest {
            PhoneItem::Reply {
                progress,
                progress_cut,
                ..
            } if !progress.is_empty() => {
                // Reserve the cut flag before sharing the mandatory space.
                *progress_cut = true;
                std::mem::take(progress)
            }
            _ => Vec::new(),
        };
        let room = LIST_BUDGET.saturating_sub(wire_len(&*self) + wire_len(&newest) + 1);
        self.head.text = head;
        self.head.truncated |= cut_to(&mut self.head.text, room / 2);
        let left = room - (wire_len(&self.head.text) - 2).min(room);
        if let (Some(words), Some((text, truncated))) = (words, newest.words()) {
            *text = words;
            *truncated |= cut_to(text, left);
        }
        if !progress.is_empty() {
            // A field and its array delimiters take four bytes in addition
            // to the JSON key. Keep the newest blocks that fit beside the
            // head, closing words, and any already-cut queued posts.
            let mut room = LIST_BUDGET.saturating_sub(
                wire_len(&*self) + wire_len(&newest) + 1 + wire_len("progress") + 4,
            );
            let keep = progress
                .iter()
                .rev()
                .take_while(|line| {
                    let len = wire_len(*line) + 1;
                    if len > room {
                        return false;
                    }
                    room -= len;
                    true
                })
                .count();
            if let PhoneItem::Reply {
                progress: kept,
                progress_cut,
                ..
            } = &mut newest
            {
                *progress_cut = keep < progress.len();
                let skip = progress.len() - keep;
                *kept = progress.into_iter().skip(skip).collect();
            }
        }
        newest
    }
}

impl PhoneItem {
    /// A post's or a reply's words and whether they were cut; the other
    /// items carry short lines only.
    fn words(&mut self) -> Option<(&mut String, &mut bool)> {
        match self {
            PhoneItem::User {
                text, truncated, ..
            }
            | PhoneItem::Reply {
                text, truncated, ..
            }
            | PhoneItem::Approval {
                command: text,
                truncated,
                ..
            } => Some((text, truncated)),
            _ => None,
        }
    }
}

/// `text` cut, with `…`, so its JSON takes at most `bytes` inside its
/// quotes; whether it was cut.
fn cut_to(text: &mut String, bytes: usize) -> bool {
    if wire_len(text.as_str()) - 2 <= bytes {
        return false;
    }
    let mark = '…'.len_utf8();
    let mut end = 0;
    if bytes >= mark {
        let mut used = mark;
        for (index, letter) in text.char_indices() {
            used += wire_len(&letter) - 2;
            if used > bytes {
                break;
            }
            end = index + letter.len_utf8();
        }
    }
    text.truncate(end);
    if bytes >= mark {
        text.push('…');
    }
    true
}

/// A bot's newest threads (a `list` answer naming its bot) as they leave
/// this Mac: each the row a phone's room draws (`PhoneThreadRow::of`), which
/// keeps no path. An outside bot connection reads its list through it, as it
/// reads a page through [`PhoneThreadPage`] (mission-157): what of a thread
/// leaves this Mac is decided here, once, for the phone and the relay alike.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PhoneThreadList {
    pub threads: Vec<PhoneThreadRow>,
    /// Older threads exist past the list's limit.
    pub more: bool,
}

impl PhoneThreadList {
    /// The list from a `list` answer; an answer that is not one is refused.
    pub fn of_wire(list: Value) -> Result<Self, serde_json::Error> {
        #[derive(Deserialize)]
        struct ListIn {
            threads: Vec<DeskThreadRow>,
            more: bool,
        }
        let list: ListIn = serde_json::from_value(list)?;
        Ok(Self {
            threads: list.threads.iter().map(PhoneThreadRow::of).collect(),
            more: list.more,
        })
    }
}

/// What ■ gave back to the phone that pressed it (`DeskThreadStopped`): a
/// message's words. One with a file or a chip of the desktop's (a session, a
/// project, a thread) is given as none: the phone's box holds words alone,
/// so it could not send the rest again, and a message the phone never says
/// it holds stays in the conversation.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PhoneThreadStopped {
    pub back: Option<String>,
    /// The message, which `stop_taken` names; none with no `back`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<u64>,
    #[serde(skip_serializing_if = "is_false")]
    pub thread_leaves: bool,
}

impl PhoneThreadStopped {
    /// The core's answer to `stop`; one that is not is refused.
    pub fn of_wire(stopped: Value) -> Result<Self, serde_json::Error> {
        #[derive(Deserialize)]
        struct StoppedIn {
            back: Option<BackIn>,
            #[serde(default)]
            item: Option<u64>,
            #[serde(default)]
            thread_leaves: bool,
        }
        #[derive(Deserialize)]
        struct BackIn {
            text: String,
            mentions: Vec<DeskMention>,
            kept: Vec<FileIn>,
        }
        let stopped: StoppedIn = serde_json::from_value(stopped)?;
        let words = stopped.back.filter(|back| {
            back.mentions.is_empty() && back.kept.is_empty() && pathless(&back.text) == back.text
        });
        Ok(words.map_or_else(Self::default, |back| Self {
            back: Some(back.text),
            item: stopped.item,
            thread_leaves: stopped.thread_leaves,
        }))
    }
}

/// Older rows from a `list` answer, oldest first, as a room's rows.
pub fn rows_of_wire(list: Value) -> Result<(Vec<PhoneThreadRow>, bool), serde_json::Error> {
    #[derive(Deserialize)]
    struct ListIn {
        rows: Vec<DeskThreadRow>,
        more: bool,
    }
    let list: ListIn = serde_json::from_value(list)?;
    Ok((
        list.rows.iter().map(PhoneThreadRow::of).collect(),
        list.more,
    ))
}

fn phone_item(item: ItemIn, cards: &[CardIn]) -> Option<PhoneItem> {
    Some(match item {
        ItemIn::User {
            id,
            text,
            at_ms,
            mentions,
            attachments,
            author,
            spoken,
            call,
        } => {
            let (text, truncated) = capped(plain_mentions(&text, &mentions));
            PhoneItem::User {
                id,
                text,
                truncated,
                at_ms,
                mentions: phone_mentions(&mentions),
                files: attachments.into_iter().map(PhoneFile::from).collect(),
                from: author.program().map(str::to_owned),
                connection: author.connection_name().map(str::to_owned),
                spoken,
                call,
                author: matches!(
                    author,
                    crate::model::DeskThreadOpener::Bot { .. }
                        | crate::model::DeskThreadOpener::Automation { .. }
                )
                .then_some(author),
            }
        }
        ItemIn::Reply {
            id,
            agent,
            text,
            at_ms,
            state,
            mentions,
            missions,
            automations,
            automation_drafts,
            told_threads,
            changed_automations,
            lines,
            lines_cut,
            end,
            bot,
        } => {
            // As on desktop, a turn with visible work has an activity
            // line. Only a successful empty reply with no activity shows
            // the silent command's completion line.
            let command_finished = text
                .is_empty()
                .then_some(state == DeskReplyState::Done && lines.is_empty() && lines_cut == 0);
            let mut before = None;
            let mut progress = Vec::new();
            for line in lines.into_iter().rev() {
                match line {
                    ReplyLineIn::Item { id } => before = Some(id),
                    ReplyLineIn::Tool { call }
                        if call["sessionUpdate"] == "agent_message_chunk" =>
                    {
                        if let Some(text) = call.pointer("/content/text").and_then(Value::as_str) {
                            progress.push(PhoneProgress {
                                text: pathless(text),
                                before,
                            });
                        }
                    }
                    _ => {}
                }
            }
            progress.reverse();
            let (text, truncated) = capped(pathless(&text));
            PhoneItem::Reply {
                id,
                agent,
                text,
                truncated,
                at_ms,
                state,
                sessions: mentions,
                missions,
                automations,
                automation_drafts,
                told_threads,
                changed_automations,
                progress,
                progress_cut: false,
                command_finished,
                end,
                bot,
            }
        }
        ItemIn::Letter {
            thread,
            id,
            name,
            letter_kind,
            line,
            at_ms,
            agent_kind,
        } => PhoneItem::Letter {
            thread,
            id,
            name,
            letter_kind,
            line: pathless(&line),
            at_ms,
            agent_kind,
        },
        ItemIn::Handed {
            thread,
            id,
            name,
            letter_kind,
            line,
            agent_kind,
        } => PhoneItem::Handed {
            thread,
            id,
            name,
            letter_kind,
            line: pathless(&line),
            agent_kind,
        },
        ItemIn::Answered {
            id,
            name,
            sent,
            answer,
            words,
            at_ms,
        } => PhoneItem::Answered {
            id,
            name,
            sent: pathless(&sent),
            answer,
            words: words.map(|words| pathless(&words)),
            at_ms,
        },
        ItemIn::SessionEnd {
            id,
            name,
            end,
            at_ms,
        } => PhoneItem::SessionEnd {
            id,
            name,
            end,
            at_ms,
        },
        ItemIn::MissionAnswer {
            id,
            mission,
            question,
            answer,
            option,
            key,
            at_ms,
        } => PhoneItem::MissionAnswer {
            id,
            mission,
            question: pathless(&question),
            answer: pathless(&answer),
            option,
            key,
            at_ms,
        },
        ItemIn::Ask {
            id,
            question,
            choices,
            session,
            at_ms,
            answer,
            replaced,
            screen,
            bot,
            lost,
        } => PhoneItem::Ask {
            id,
            question: pathless(&question),
            choices: choices.iter().map(|choice| pathless(choice)).collect(),
            session: session.map(|session| session.name),
            at_ms,
            answer,
            replaced,
            screen: screen.is_some(),
            bot,
            lost,
        },
        ItemIn::Approval {
            id,
            card,
            command,
            state,
            folder,
            reason,
            runs,
            plan_runs,
            options,
            chosen,
            answer,
            refusal,
            bot,
        } => {
            let waits = state == DeskApprovalState::Waiting;
            // Together no longer than one message, so the card fits a frame
            // beside the head as any newest item does.
            let (mut left, mut truncated) = (TEXT_CHARS, false);
            let mut shown = |text: String| {
                let kept: String = text.chars().take(left).collect();
                truncated |= kept.len() < text.len();
                left -= kept.chars().count();
                kept
            };
            let (command, folder, reason, runs, plan_runs) = if waits {
                (
                    shown(command),
                    folder.map(&mut shown),
                    reason.map(&mut shown),
                    runs.into_iter().map(&mut shown).collect(),
                    plan_runs.into_iter().map(&mut shown).collect(),
                )
            } else {
                (
                    command.chars().take(COMMAND_CHARS).collect(),
                    None,
                    None,
                    Vec::new(),
                    Vec::new(),
                )
            };
            PhoneItem::Approval {
                id,
                card,
                command,
                truncated,
                state,
                options: if waits { options } else { Vec::new() },
                folder,
                reason,
                runs,
                plan_runs,
                chosen,
                answer,
                refusal: refusal.map(|line| line.chars().take(COMMAND_CHARS).collect()),
                bot,
            }
        }
        ItemIn::Notice {
            id,
            notice,
            agent,
            detail,
            bot,
            limit,
        } => PhoneItem::Notice {
            id,
            notice,
            agent,
            detail: detail.filter(|_| {
                matches!(
                    notice,
                    DeskNotice::GuestJoined
                        | DeskNotice::GuestLeft
                        | DeskNotice::BotRefused
                        | DeskNotice::SeatsFull
                        | DeskNotice::BotHeld
                )
            }),
            bot,
            limit: limit.map(phone_limit),
        },
        ItemIn::Job { id, job_id } => {
            let card = cards.iter().find(|card| card.id == job_id);
            PhoneItem::Job {
                id,
                title: card.map(|card| card.title.clone()),
                agent_kind: card.and_then(|card| card.agent_kind.clone()),
                mark: card.and_then(|card| card.mark),
            }
        }
        ItemIn::Profile {
            id,
            agent: Some(agent),
        } => PhoneItem::Switched { id, agent },
        ItemIn::Topic { id, at_ms } => PhoneItem::Topic { id, at_ms },
        ItemIn::Profile { agent: None, .. } | ItemIn::Other => return None,
    })
}

fn phone_mentions(mentions: &[DeskMention]) -> Vec<PhoneMention> {
    mentions
        .iter()
        .map(|mention| PhoneMention {
            kind: mention.kind,
            name: mention.name.clone(),
        })
        .collect()
}

/// The operator's words with each chip's token (`@<kind>(<id> <name>)`)
/// read as `@<name>`, so no path or pane in a token reaches the phone.
fn plain_mentions(text: &str, mentions: &[DeskMention]) -> String {
    let mut tokens: Vec<(String, String)> = mentions
        .iter()
        .map(|mention| {
            (
                format!(
                    "@{}({} {})",
                    kind_word(mention.kind),
                    mention.id,
                    mention.name
                ),
                format!("@{}", mention.name),
            )
        })
        .collect();
    // The longest token first, so one that holds another is read whole.
    tokens.sort_by_key(|(token, _)| std::cmp::Reverse(token.len()));
    let mut plain = text.to_owned();
    for (token, name) in tokens {
        plain = plain.replace(&token, &name);
    }
    pathless(&plain)
}

const PROJECT_TOKEN: &str = "@project(";

/// `text` with each project token (`@project(<path> <name>)`) holding its
/// name in its path's place, for words that came with no list of mentions: a
/// reply's, a row's, a post typed on the command line. The phone's parts
/// draw the same chip from it (`markedName`, `web/src/desk.ts`), and the path
/// stays on this Mac. A token a title's cut left open loses what it holds.
pub(crate) fn pathless(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(PROJECT_TOKEN) {
        let inside = &rest[at + PROJECT_TOKEN.len()..];
        out.push_str(&rest[..at]);
        match token_end(inside) {
            Some(end) if inside[end..].starts_with(')') => {
                let name = project_name(&inside[..end]);
                out.push_str(&format!("{PROJECT_TOKEN}{name} {name})"));
                rest = &inside[end + 1..];
            }
            end => {
                out.push_str("@project…");
                rest = &inside[end.unwrap_or(inside.len())..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Where a token's inside ends: at the bracket that closes it, the pairs a
/// folder's own name holds read past, or at its line's end when none does.
fn token_end(inside: &str) -> Option<usize> {
    let mut open = 0usize;
    inside.char_indices().find_map(|(at, letter)| {
        match letter {
            '(' => open += 1,
            ')' if open > 0 => open -= 1,
            ')' | '\n' => return Some(at),
            _ => {}
        }
        None
    })
}

/// The name in a project token, whose path may hold spaces: the words after
/// the path they are the last folder of, else what follows the path's last
/// folder, else that folder.
fn project_name(inside: &str) -> &str {
    let named = inside.match_indices(' ').find_map(|(at, _)| {
        let (path, name) = (&inside[..at], &inside[at + 1..]);
        (path == name || path.rsplit(['/', '\\']).next() == Some(name)).then_some(name)
    });
    named.unwrap_or_else(|| {
        let folder = inside.rsplit(['/', '\\']).next().unwrap_or(inside);
        match folder.split_once(' ') {
            Some((_, name)) if !name.trim().is_empty() => name,
            _ => folder,
        }
    })
}

fn kind_word(kind: DeskMentionKind) -> &'static str {
    match kind {
        DeskMentionKind::Session => "session",
        DeskMentionKind::Project => "project",
        DeskMentionKind::Thread => "thread",
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_project_token_keeps_its_name_and_never_its_path() {
        for (words, kept) in [
            (
                "look at @project(/srv/me/app app), then go",
                "look at @project(app app), then go",
            ),
            (
                "@project(/srv/my work/my app my app) and @project(C:\\work\\site site)",
                "@project(my app my app) and @project(site site)",
            ),
            // A label of its own, and a path with no name beside it.
            ("@project(/srv/me/app The app)", "@project(The app The app)"),
            ("@project(/srv/me/app)", "@project(app app)"),
            // A folder whose own name holds brackets.
            (
                "@project(/srv/me/clients (old)/acme acme) done",
                "@project(acme acme) done",
            ),
            // A title's cut left the token open.
            ("fix @project(/srv/me/ap", "fix @project…"),
            ("@session(p1 build) stays", "@session(p1 build) stays"),
        ] {
            assert_eq!(pathless(words), kept);
        }
    }

    pub(crate) fn row(number: u64) -> Value {
        json!({
            "number": number, "bot": "b1", "opener": {"kind": "operator"}, "at_unix_ms": 1,
            "last_at_unix_ms": 2, "agent": "claude", "title": "1.3.1 서명 확인해 줘", "text": "1.3.1 서명 확인해 줘\nsecret post",
            "text_cut": false, "files": 1,
            "attachments": [{"name": "a.png", "bytes": 1, "path": "/secret/desk/a.png"}],
            "preview": {"kind": "text", "text": "확인할게요"}, "summary": null, "replies": 3,
            "sessions": 2, "state": "asking", "wait": null, "unread": true, "mark": "turn",
            "mark_read": false, "blocked": null, "rev": 9,
        })
    }

    fn page(items: Value) -> Value {
        json!({
            "row": row(4), "agent": "claude", "model": null, "effort": null,
            "head": {"item": 1, "text": "@project(/secret/hide-site hide-site) 서명 확인해 줘",
                "mentions": [{"kind": "project", "id": "/secret/hide-site", "name": "hide-site"}],
                "attachments": [{"name": "a.png", "bytes": 1, "path": "/secret/desk/a.png"}], "at_unix_ms": 1},
            "items": items, "more": false,
            "queued": [{"id": 9, "text": "끝나면 알려 줘", "at_ms": 3, "mentions": []}],
            "queued_max": 8, "queued_paused": false, "queued_held": false, "queued_cleared": null,
            "spawned": [{"job_id": "j1", "pane_id": "secret-pane-1", "card": {"id": "x", "title": "release-check",
                "agent_kind": "claude", "mark": "going", "project": {"label": "secret"}, "outputs": [{"path": "/secret/out.png"}]}}],
            "cards": [], "records": [{"pane_id": "secret-pane-2", "cwd": "/secret/cwd"}], "gone_threads": [],
        })
    }

    /// Round-3 decision 13 on the phone: a main bot reply that tells runs
    /// carries their threads in order, a reply without them (an older Mac's
    /// among them) carries none, and a named thread's row comes with the
    /// reply though the message it started from is not on the page.
    #[test]
    fn a_reply_that_tells_runs_carries_their_threads_and_rows() {
        let reply = |id: u64, threads: Option<Value>| {
            let mut reply = json!({"kind":"reply","id":id,"agent":"claude","text":"two found","at_ms":5,"state":"done","mentions":[],"missions":[]});
            if let Some(threads) = threads {
                reply["automation_threads"] = threads;
            }
            reply
        };
        let mut wire = page(json!([reply(7, Some(json!([9, 3]))), reply(8, None)]));
        // The automations a reply's turn changed come with it too (round-3 정한 것 3).
        wire["items"][0]["changed_automations"] = json!(["u8o8o7"]);
        let mut started_elsewhere = row(9);
        started_elsewhere["origin"] =
            json!({"item":1,"conversation":4,"asked_in":"thread","opened_by":"automation"});
        let mut unnamed = row(5);
        unnamed["origin"] =
            json!({"item":2,"conversation":4,"asked_in":"thread","opened_by":"operator"});
        wire["threads"] = json!([started_elsewhere, row(3), unnamed]);
        let got = serde_json::to_value(PhoneThreadPage::of_wire(wire).unwrap()).unwrap();
        assert_eq!(
            got["items"][0]["automation_threads"],
            json!([9, 3]),
            "{got}"
        );
        assert!(got["items"][1].get("automation_threads").is_none(), "{got}");
        assert_eq!(got["items"][0]["changed_automations"], json!(["u8o8o7"]));
        assert!(
            got["items"][1].get("changed_automations").is_none(),
            "{got}"
        );
        let rows: Vec<u64> = got["threads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["number"].as_u64().unwrap())
            .collect();
        assert_eq!(
            rows,
            [9, 3],
            "a row neither started nor named here stays off"
        );
    }

    #[test]
    fn starting_words_and_visible_thread_lines_keep_no_paths() {
        let mut wire = page(
            json!([{"kind":"user","id":7,"text":"go","at_ms":1},{"kind":"letter","id":8,"thread":2,"name":"bot","letter_kind":"report","line":"done","at_ms":2}]),
        );
        wire["head"]["is_start"] = json!(true);
        wire["start"] = wire["head"].clone();
        wire["start"]["author"] = json!({"kind":"operator"});
        let mut child = row(2);
        child["origin"] =
            json!({"item":7,"conversation":4,"asked_in":"thread","opened_by":"operator"});
        wire["threads"] = json!([child]);
        let got = serde_json::to_value(PhoneThreadPage::of_wire(wire).unwrap()).unwrap();
        assert_eq!(got["head"]["is_start"], true);
        assert_eq!(got["start"]["files"][0]["name"], "a.png");
        assert_eq!(got["threads"][0]["number"], 2);
        assert_eq!(got["items"][1]["thread"], 2);
        assert!(!got.to_string().contains("/secret"));
    }

    fn progress_line(text: &str) -> Value {
        json!({"kind": "tool", "at": 0, "call": {
            "sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}
        }})
    }

    #[test]
    fn progress_survives_a_reply_without_closing_words_and_anchors_before_its_card() {
        let wire = page(json!([
            {"kind": "approval", "id": 8, "card": "command", "command": "check", "state": "waiting"},
            {"kind": "reply", "id": 10, "agent": "claude", "text": "", "at_ms": 10, "state": "done",
                "lines": [
                    progress_line("The signing key expires tomorrow."),
                    {"kind": "item", "at": 0, "id": 8},
                    {"kind": "tool", "at": 0, "call": {"sessionUpdate": "tool_call", "rawInput": "/secret/tool"}},
                    progress_line("I will wait for your choice.")
                ]},
            {"kind": "reply", "id": 11, "agent": "claude", "text": "", "at_ms": 11, "state": "done"}
        ]));
        let wire = serde_json::to_value(PhoneThreadPage::of_wire(wire).unwrap()).unwrap();
        let reply = &wire["items"][1];
        assert_eq!(reply["text"], "");
        assert_eq!(reply["command_finished"], false);
        assert_eq!(
            reply["progress"],
            json!([
                {"text": "The signing key expires tomorrow.", "before": 8},
                {"text": "I will wait for your choice."}
            ])
        );
        assert!(!wire.to_string().contains("/secret/tool"));
        assert_eq!(wire["items"][2]["command_finished"], true);
    }

    #[test]
    fn a_local_program_is_named_on_the_phone_row_post_and_queue() {
        let writer = json!({"kind": "operator", "from": "Muse"});
        let mut wire = page(json!([
            {"kind": "user", "id": 7, "text": "mine", "at_ms": 7, "author": writer},
            {"kind": "user", "id": 8, "text": "plain", "at_ms": 8}
        ]));
        wire["row"]["opener"] = writer.clone();
        wire["queued"][0]["author"] = writer.clone();
        let wire = serde_json::to_value(PhoneThreadPage::of_wire(wire).unwrap()).unwrap();
        for field in [&wire["row"], &wire["items"][0], &wire["queued"][0]] {
            assert_eq!(field["from"], "Muse");
            assert!(field.get("connection").is_none());
        }
        assert!(wire["items"][1].get("from").is_none());
    }

    /// A spoken message (talk mode) carries its 🎤 to the phone, posted or
    /// waiting, and a typed one, as an older Mac's, carries none.
    #[test]
    fn a_spoken_message_reaches_the_phone_marked_and_a_typed_one_unmarked() {
        let mut wire = page(json!([
            {"kind": "user", "id": 7, "text": "들려?", "at_ms": 7, "spoken": true},
            {"kind": "user", "id": 8, "text": "typed", "at_ms": 8}
        ]));
        wire["queued"][0]["spoken"] = json!(true);
        let wire = serde_json::to_value(PhoneThreadPage::of_wire(wire).unwrap()).unwrap();
        assert_eq!(wire["items"][0]["spoken"], true);
        assert!(wire["items"][1].get("spoken").is_none());
        assert_eq!(wire["queued"][0]["spoken"], true);
    }

    /// PRD external-connections B11, B38: a post an outside connection
    /// wrote names it on the phone, by the name it kept; the operator's
    /// and an automation's posts carry no name there.
    #[test]
    fn a_connections_post_names_the_connection_on_the_phone() {
        let wire = page(json!([
            {"kind": "user", "id": 7, "text": "mine", "at_ms": 7},
            {"kind": "user", "id": 8, "text": "theirs", "at_ms": 8,
                "author": {"kind": "connection", "id": "00000000000000a7", "name": "Hermes"}},
            {"kind": "user", "id": 9, "text": "scheduled", "at_ms": 9,
                "author": {"kind": "automation", "id": "a1", "name": "daily", "day": "12-06"}}
        ]));
        let wire = serde_json::to_value(PhoneThreadPage::of_wire(wire).unwrap()).unwrap();
        let named: Vec<_> = wire["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item.get("connection").cloned())
            .collect();
        assert_eq!(named, [None, Some(json!("Hermes")), None]);
        assert!(!wire.to_string().contains("00000000000000a7"));
    }

    /// The line where another agent went on (ADR 0066) reaches the
    /// phone with that agent; a profile's own change stays the desktop's.
    #[test]
    fn the_agent_a_blocked_thread_went_on_with_reaches_the_phone() {
        let wire = page(json!([
            {"kind": "profile", "id": 7, "name": "work"},
            {"kind": "profile", "id": 8, "name": null, "agent": "codex"}
        ]));
        let wire = serde_json::to_value(PhoneThreadPage::of_wire(wire).unwrap()).unwrap();
        assert_eq!(
            wire["items"],
            json!([{"kind": "switched", "id": 8, "agent": "codex"}])
        );
    }

    /// V2, mission-163: the room's new-topic divider and the line where
    /// another agent went on reach the phone in their place, and a page's
    /// waiting switch with them; a phone before either passes them by, as
    /// it does any kind it does not know.
    #[test]
    fn a_new_topic_and_a_switch_reach_the_phone_in_their_place() {
        let mut wire = page(json!([
            {"kind": "user", "id": 6, "text": "pay by card", "at_ms": 6, "mentions": []},
            {"kind": "topic", "id": 7, "at_ms": 7},
            {"kind": "profile", "id": 8, "name": null, "agent": "pi"},
            {"kind": "user", "id": 9, "text": "plan a trip", "at_ms": 9, "mentions": []}
        ]));
        wire["switch"] = json!({"agent": "codex", "model": null, "effort": null});
        let page = serde_json::to_value(PhoneThreadPage::of_wire(wire).unwrap()).unwrap();
        let kinds: Vec<&str> = page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["kind"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["user", "topic", "switched", "user"]);
        assert_eq!(
            page["items"][1],
            json!({"kind": "topic", "id": 7, "at_ms": 7})
        );
        assert_eq!(page["switch"]["agent"], "codex");
    }

    /// A stopped reply reaches the phone with the end the core wrote, which
    /// it draws as the desktop's end line; a reply without one carries none.
    #[test]
    fn a_stopped_replys_end_reaches_the_phone() {
        let wire = page(json!([
            {"kind": "reply", "id": 10, "agent": "claude", "text": "Reading", "at_ms": 10, "state": "stopped",
                "end": {"reason": "interrupted", "worked_ms": 25000}},
            {"kind": "reply", "id": 11, "agent": "claude", "text": "Kept before", "at_ms": 11, "state": "stopped"}
        ]));
        let wire = serde_json::to_value(PhoneThreadPage::of_wire(wire).unwrap()).unwrap();
        let replies = wire["items"].as_array().unwrap();
        let end = |id: u64| replies.iter().find(|item| item["id"] == id).unwrap()["end"].clone();
        assert_eq!(
            end(10),
            json!({"reason": "interrupted", "worked_ms": 25000})
        );
        assert_eq!(end(11), Value::Null);
    }

    #[test]
    fn the_newest_reply_keeps_its_latest_progress_when_activity_fills_the_frame() {
        // JSON escapes each newline, so activity alone can push this bounded
        // turn over the phone budget even though all its lines fit in Desk.
        let long = format!("{} done.", "\\\n".repeat(7_000));
        let mut lines = vec![progress_line(&long); 9];
        lines.push(progress_line("The latest explanation."));
        let mut wire = page(json!([
            {"kind": "user", "id": 7, "text": "Check signing.", "at_ms": 7},
            {"kind": "reply", "id": 10, "agent": "claude", "text": "", "at_ms": 10, "state": "done", "lines": lines}
        ]));
        wire["head"]["text"] = json!("가".repeat(TEXT_CHARS));
        wire["queued"] = json!([{"id": 11, "text": long.repeat(5)}]);
        let page = PhoneThreadPage::of_wire(wire).unwrap();
        assert!(wire_len(&page) <= LIST_BUDGET);
        let PhoneItem::Reply {
            id,
            progress,
            progress_cut,
            command_finished,
            ..
        } = page.items.last().unwrap()
        else {
            panic!("the newest reply must survive");
        };
        assert_eq!(*id, 10);
        assert!(*progress_cut);
        assert_eq!(progress.last().unwrap().text, "The latest explanation.");
        assert_eq!(*command_finished, Some(false));
    }

    /// mission-135 phone-files: a sent file reaches the phone as its name and
    /// the name Hide kept it under, the folder never; a path whose last part
    /// is not a name Hide gives (a file named in place) has no stored name.
    #[test]
    fn a_sent_file_carries_the_name_hide_kept_it_under_and_no_folder() {
        let stored = "01234567-0123-4123-8123-0123456789ab-0-화면.png";
        let files = |path: &str| {
            let mut wire = page(json!([
                {"kind": "user", "id": 2, "text": "봐 줘", "at_ms": 2, "mentions": [],
                    "attachments": [{"name": "화면.png", "bytes": 3, "path": path}]},
            ]));
            wire["head"]["attachments"] = json!([{"name": "화면.png", "bytes": 3, "path": path}]);
            let page = PhoneThreadPage::of_wire(wire).unwrap();
            let PhoneItem::User { files, .. } = &page.items[0] else {
                panic!("the operator's message");
            };
            assert_eq!(
                &page.head.files, files,
                "the first post's files as a message's"
            );
            serde_json::to_value(files).unwrap()
        };
        for folder in ["/secret/state/desk/", "C:\\secret\\state\\desk\\"] {
            let sent = files(&format!("{folder}{stored}"));
            assert_eq!(sent, json!([{"name": "화면.png", "stored": stored}]));
            assert!(!sent.to_string().contains("secret"), "{sent}");
        }
        assert_eq!(
            files("/secret/notes/화면.png"),
            json!([{"name": "화면.png"}])
        );
    }

    /// mission-135 tray-phone: the page carries the thread's question as
    /// the desktop's tray reads it, its words cut to one line and the pane of
    /// a session it names left on the Mac; a page with none carries none.
    #[test]
    fn a_page_carries_its_question_for_the_tray_without_a_pane() {
        let mut wire = page(json!([]));
        wire["question"] = json!({"id": "desk:4:9", "thread": 4, "bot": "b", "title": "t", "since_unix_ms": 9,
            "ask": {"kind": "session", "name": "release-check", "pane_id": "secret-pane-1", "line": "키를 바꿀까요?\n둘째 줄"},
            "menu": {"replies": 1, "unread": false, "running": 0}});
        let sent = serde_json::to_value(PhoneThreadPage::of_wire(wire).unwrap()).unwrap();
        assert_eq!(
            sent["question"],
            json!({"id": "desk:4:9", "since_unix_ms": 9,
                "ask": {"kind": "session", "name": "release-check", "line": "키를 바꿀까요?"}})
        );
        assert!(!sent.to_string().contains("secret-pane"), "{sent}");
        let none =
            serde_json::to_value(PhoneThreadPage::of_wire(page(json!([]))).unwrap()).unwrap();
        assert!(none.get("question").is_none());
    }

    /// An older session address never grants the thread a pane on a new core.
    #[test]
    fn a_threads_question_never_carries_a_conductor_pane() {
        let mut wire = page(json!([]));
        wire["question"] = json!({"id": "desk:4:9", "thread": 4, "bot": "b", "title": "t", "since_unix_ms": 9,
            "mission_device": "device-b", "mission_pane": "remote:device-b:pane:w1:p2",
            "ask": {"kind": "session", "name": "conductor", "pane_id": "remote:device-b:pane:w1:p2", "line": "Approve?"},
            "menu": {"replies": 1, "unread": false, "running": 0}});
        let sent = serde_json::to_value(PhoneThreadPage::of_wire(wire).unwrap()).unwrap();
        assert_eq!(
            sent["question"],
            json!({"id": "desk:4:9", "since_unix_ms": 9,
            "ask": {"kind": "session", "name": "conductor", "line": "Approve?"}})
        );
    }

    /// B36, B46, B49: the thread's words, its letters, what the bot
    /// answered, its question card and the missions a reply names reach the
    /// phone; no path, tool call, letter body, record or output does.
    #[test]
    fn a_page_keeps_the_words_and_card_and_nothing_private() {
        let page = PhoneThreadPage::of_wire(page(json!([
            {"kind": "letter", "id": 2, "agent_id": "a1", "pane_id": "secret-pane-1", "name": "release-check",
                "letter_kind": "question", "line": "다시 빌드할까요?", "body": "secret body", "letter_id": "l1", "at_ms": 2},
            {"kind": "answered", "id": 3, "agent_id": "a1", "pane_id": "secret-pane-1", "name": "release-check",
                "sent": "pnpm package --sign", "at_ms": 2},
            {"kind": "reply", "id": 4, "agent": "claude", "text": "@mission(m7 배포 점검) 미션을 띄웠어요",
                "at_ms": 3, "state": "done", "thought_ms": 10,
                "lines": [{"kind": "tool", "at": 0, "call": {"secret": "/secret/tool"}}],
                "mentions": [], "missions": [{"id": "m7", "title": "배포 점검"}]},
            {"kind": "job", "id": 5, "job_id": "j1"},
            {"kind": "model", "id": 6, "model": "opus", "effort": null},
            {"kind": "ask", "id": 7, "question": "서명 키를 새로 만들까요?", "choices": ["새로 만들기", "멈추기"],
                "session": {"agent_id": "a1", "pane_id": "secret-pane-1", "name": "release-check"}, "at_ms": 4,
                "answer": null, "screen": "s-1-a"},
            {"kind": "session_end", "id": 9, "agent_id": "a1", "pane_id": "secret-pane-1", "name": "release-check",
                "end": "error", "turn": 1, "at_ms": 5},
            {"kind": "mission_answer", "id": 10, "mission": "mission-148", "question": "목록 열을 어떻게 할까요?",
                "answer": "실시간으로 따라오게", "option": 1, "key": 3, "node": "rail", "at_ms": 6},
            {"kind": "later_kind", "id": 8},
        ])))
        .unwrap();
        assert_eq!(page.head.text, "@hide-site 서명 확인해 줘");
        assert_eq!(
            page.head.files,
            [PhoneFile {
                name: "a.png".to_owned(),
                stored: None
            }]
        );
        let kinds: Vec<&str> = page
            .items
            .iter()
            .map(|item| match item {
                PhoneItem::Letter { .. } => "letter",
                PhoneItem::Answered { .. } => "answered",
                PhoneItem::Reply { .. } => "reply",
                PhoneItem::Job { .. } => "job",
                PhoneItem::Switched { .. } => "switched",
                PhoneItem::Ask { .. } => "ask",
                PhoneItem::SessionEnd { .. } => "session_end",
                PhoneItem::MissionAnswer { .. } => "mission_answer",
                _ => "other",
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "letter",
                "answered",
                "reply",
                "job",
                "ask",
                "session_end",
                "mission_answer"
            ]
        );
        assert_eq!(
            page.items[6],
            PhoneItem::MissionAnswer {
                id: 10,
                mission: "mission-148".into(),
                question: "목록 열을 어떻게 할까요?".into(),
                answer: "실시간으로 따라오게".into(),
                option: Some(1),
                key: 3,
                at_ms: 6,
            }
        );
        assert_eq!(
            page.items[5],
            PhoneItem::SessionEnd {
                id: 9,
                name: "release-check".into(),
                end: crate::model::SessionEnd::Error,
                at_ms: 5,
            }
        );
        assert_eq!(
            page.items[3],
            PhoneItem::Job {
                id: 5,
                title: Some("release-check".into()),
                agent_kind: Some("claude".into()),
                mark: Some(RowMark::Going),
            }
        );
        let PhoneItem::Ask {
            session,
            choices,
            screen,
            ..
        } = &page.items[4]
        else {
            panic!("an ask");
        };
        assert!(*screen, "Hide's own question is told from the agent's");
        assert_eq!(session.as_deref(), Some("release-check"));
        assert_eq!(choices.len(), 2);
        assert_eq!(page.queued[0].text, "끝나면 알려 줘");
        assert_eq!(page.row.number, 4);
        let wire = serde_json::to_string(&page).unwrap();
        for private in ["secret", "/desk/", "\"lines\"", "body"] {
            assert!(!wire.contains(private), "{private} in {wire}");
        }
    }

    /// PRD bot-other-device 6: a waiting card says to a phone all the
    /// computer's says, what its options are among them, and marks words it
    /// cut; an answered one keeps its short line and what was pressed.
    #[test]
    fn a_waiting_card_reaches_the_phone_with_its_options_and_an_answered_one_with_the_pick() {
        let options = json!([
            {"id": "allow-once", "kind": "allow_once", "name": "Yes"},
            {"id": "reject-once", "kind": "reject_once", "name": "No"},
        ]);
        let long = "x".repeat(300);
        let card = |id: u64, state: &str, command: &str| {
            json!({"kind": "approval", "id": id, "card": "command", "command": command,
                "folder": "/work/site", "reason": "to clean up", "options": options, "state": state,
                "runs": ["pnpm build"], "plan_runs": ["pnpm test"]})
        };
        let mut answered = card(4, "rejected", &long);
        answered["chosen"] = json!("reject_once");
        answered["answer"] = json!("No");
        answered["refusal"] = json!("그 폴더는 두세요");
        let sent = |items: Value| {
            serde_json::to_value(PhoneThreadPage::of_wire(page(items)).unwrap()).unwrap()["items"]
                .clone()
        };
        let items = sent(json!([answered, card(5, "waiting", &long)]));
        assert_eq!(
            items[0],
            json!({"kind": "approval", "id": 4, "card": "command", "command": "x".repeat(200),
                "state": "rejected", "chosen": "reject_once", "answer": "No", "refusal": "그 폴더는 두세요"})
        );
        assert_eq!(
            items[1],
            json!({"kind": "approval", "id": 5, "card": "command", "command": long,
                "state": "waiting", "options": options, "folder": "/work/site", "reason": "to clean up",
                "runs": ["pnpm build"], "plan_runs": ["pnpm test"]})
        );
        let items = sent(json!([card(6, "waiting", &"가".repeat(TEXT_CHARS + 1))]));
        assert_eq!(items[0]["truncated"], true);
        assert_eq!(items[0]["options"], options);
    }

    /// The reply box's context share reaches the phone as the computer's
    /// page carries it, and a page with none (unknown, or an older
    /// computer's) sends none.
    #[test]
    fn a_page_carries_its_context_share_only_when_the_computer_knows_it() {
        let mut known = page(json!([]));
        known["context"] = json!({"used": 45_096, "size": 1_000_000});
        let known = PhoneThreadPage::of_wire(known).unwrap();
        assert_eq!(
            known.context,
            Some(DeskContextUsage {
                used: 45_096,
                size: 1_000_000
            })
        );
        let wire = serde_json::to_value(&known).unwrap();
        assert_eq!(wire["context"], json!({"used": 45_096, "size": 1_000_000}));

        let unknown = PhoneThreadPage::of_wire(page(json!([]))).unwrap();
        assert_eq!(unknown.context, None);
        assert!(
            serde_json::to_value(&unknown)
                .unwrap()
                .get("context")
                .is_none()
        );
    }

    /// A page past the frame's budget keeps its newest items and says older
    /// ones exist.
    #[test]
    fn a_page_past_the_budget_keeps_its_newest_items() {
        // Three bytes a character: each item, at the text limit, is near a
        // quarter of the budget, so four of six fit.
        let long = "가".repeat(TEXT_CHARS);
        let items: Vec<Value> = (10..16)
            .map(|id| json!({"kind": "user", "id": id, "text": long, "at_ms": id, "mentions": []}))
            .collect();
        let forward = PhoneThreadPage::project(page(Value::Array(items.clone())), true).unwrap();
        let first: Vec<_> = forward
            .items
            .iter()
            .map(|item| match item {
                PhoneItem::User { id, .. } => *id,
                _ => 0,
            })
            .collect();
        assert_eq!(first, [10, 11, 12, 13]);
        assert!(forward.newer);
        assert!(wire_len(&forward) <= super::super::FRAME_LIMIT);
        let page = PhoneThreadPage::of_wire(page(Value::Array(items))).unwrap();
        let ids: Vec<u64> = page
            .items
            .iter()
            .map(|item| match item {
                PhoneItem::User { id, .. } => *id,
                _ => 0,
            })
            .collect();
        assert_eq!(ids, [12, 13, 14, 15]);
        assert!(page.more);
        assert!(wire_len(&page) <= super::super::FRAME_LIMIT);
    }

    /// A queue that alone passes the frame's budget is still listed whole,
    /// each reply cut to its start, the oldest first, until the page fits;
    /// the page says how many it cut, apart from `more`.
    #[test]
    fn a_queue_past_the_budget_is_cut_to_its_starts_and_says_so() {
        // Three bytes a character: each queued reply is a quarter of the budget.
        let long = "가".repeat(LIST_BUDGET / 12);
        let mut wire = page(
            json!([{"kind": "user", "id": 10, "text": "짧은 말", "at_ms": 10, "mentions": []}]),
        );
        wire["queued"] = Value::Array(
            (20..26)
                .map(|id| json!({"id": id, "text": long, "at_ms": id, "mentions": []}))
                .collect(),
        );
        let page = PhoneThreadPage::of_wire(wire).unwrap();
        let ids: Vec<u64> = page.queued.iter().map(|queued| queued.id).collect();
        assert_eq!(
            ids,
            [20, 21, 22, 23, 24, 25],
            "every queued reply is listed"
        );
        assert!(
            page.queued_cut > 0 && page.queued_cut < 6,
            "{}",
            page.queued_cut
        );
        let cut = &page.queued[0].text;
        assert!(cut.ends_with('…') && cut.chars().count() == QUEUED_CHARS + 1);
        assert_eq!(page.queued[5].text, long, "the newest stays whole");
        assert!(!page.more, "no older item is missing");
        assert!(wire_len(&page) <= super::super::FRAME_LIMIT);
        assert!(
            serde_json::to_value(&page).unwrap()["queued_cut"]
                .as_u64()
                .is_some()
        );
    }

    /// A post whose cut would not shorten its JSON (201 one-byte
    /// characters become 200 and a three-byte `…`) stays whole, and the
    /// posts behind it are still cut until the page fits.
    #[test]
    fn a_queued_post_its_cut_would_not_shorten_stays_whole() {
        let mut wire = page(
            json!([{"kind": "user", "id": 10, "text": "짧은 말", "at_ms": 10, "mentions": []}]),
        );
        let short = "a".repeat(QUEUED_CHARS + 1);
        let long = "b".repeat(64 * 1024);
        wire["queued"] = Value::Array(
            std::iter::once(json!({"id": 20, "text": short, "at_ms": 20, "mentions": []}))
                .chain(
                    (21..25).map(|id| json!({"id": id, "text": long, "at_ms": id, "mentions": []})),
                )
                .collect(),
        );
        let page = PhoneThreadPage::of_wire(wire).unwrap();
        assert_eq!(page.queued[0].text, short);
        assert!(page.queued_cut > 0);
        assert_eq!(page.items.len(), 1);
        assert!(wire_len(&page) <= super::super::FRAME_LIMIT);
    }

    /// The largest a page can be: a first post and a newest item each far
    /// past the frame (the core always gives at least one item, whatever its
    /// size) are cut at the agent conversation's limit and say so, so the
    /// newest item and the cursor before it still reach the phone.
    #[test]
    fn a_post_and_a_reply_past_the_limit_are_cut_and_say_so() {
        let huge = "가".repeat(LIST_BUDGET);
        let mut wire = page(
            json!([{"kind": "reply", "id": 10, "agent": "claude", "text": huge, "at_ms": 10, "state": "done", "mentions": [], "missions": []}]),
        );
        wire["head"]["text"] = json!(huge);
        wire["head"]["mentions"] = json!([]);
        let page = PhoneThreadPage::of_wire(wire).unwrap();
        assert!(page.head.truncated);
        assert_eq!(page.head.text.chars().count(), TEXT_CHARS);
        match &page.items[..] {
            [
                PhoneItem::Reply {
                    id: 10,
                    text,
                    truncated: true,
                    ..
                },
            ] => assert_eq!(text.chars().count(), TEXT_CHARS),
            other => panic!("the newest reply, cut: {other:?}"),
        }
        assert!(wire_len(&page) <= super::super::FRAME_LIMIT);
        let shown = serde_json::to_value(&page).unwrap();
        assert_eq!(shown["items"][0]["truncated"], true);
        // A whole one says nothing.
        let whole = PhoneThreadPage::of_wire(self::page(json!([]))).unwrap();
        assert!(
            serde_json::to_value(&whole).unwrap()["head"]
                .get("truncated")
                .is_none()
        );
    }

    /// Past the text limit's own reach: a head and a newest reply each at the
    /// limit in characters JSON writes six bytes for, beside a long mention
    /// list, still bring the reply and the cursor before it, both cut to
    /// share the frame and saying so.
    #[test]
    fn a_head_and_a_reply_that_pass_the_frame_together_share_it() {
        let wide = "\u{1}".repeat(TEXT_CHARS + 10);
        let mut wire = page(json!([
            {"kind": "user", "id": 9, "text": "older", "at_ms": 9, "mentions": [], "attachments": []},
            {"kind": "reply", "id": 10, "agent": "claude", "text": wide, "at_ms": 10, "state": "done", "mentions": [], "missions": []},
        ]));
        wire["head"]["text"] = json!(wide);
        // About 48 KB of names beside two 120 KB texts: past the frame together.
        wire["head"]["mentions"] = json!((0..600)
            .map(|index| json!({"kind": "project", "id": format!("/work/{index}"), "name": format!("project-{index:0>52}")}))
            .collect::<Vec<_>>());
        let page = PhoneThreadPage::of_wire(wire).unwrap();
        assert!(wire_len(&page) <= LIST_BUDGET, "{}", wire_len(&page));
        assert!(page.more);
        assert!(page.head.truncated && page.head.text.ends_with('…'));
        match &page.items[..] {
            [
                PhoneItem::Reply {
                    id: 10,
                    text,
                    truncated: true,
                    ..
                },
            ] => {
                assert!(
                    text.ends_with('…') && text.chars().count() > 1000,
                    "the reply keeps its share"
                );
            }
            other => panic!("the newest reply, cut to its share: {other:?}"),
        }
    }

    /// A queue that fits the budget alone still leaves room for the newest
    /// item, so the page always has its newest words and the first item
    /// older ones are read before.
    #[test]
    fn a_long_queue_leaves_room_for_the_newest_item() {
        let item = "c".repeat(20 * 1024);
        let mut wire = page(Value::Array(
            (10..13)
                .map(|id| json!({"kind": "user", "id": id, "text": item, "at_ms": id, "mentions": []}))
                .collect(),
        ));
        let queued = "d".repeat(60 * 1024);
        wire["queued"] = Value::Array(
            (20..24)
                .map(|id| json!({"id": id, "text": queued, "at_ms": id, "mentions": []}))
                .collect(),
        );
        let page = PhoneThreadPage::of_wire(wire).unwrap();
        let ids: Vec<u64> = page
            .items
            .iter()
            .map(|item| match item {
                PhoneItem::User { id, .. } => *id,
                _ => 0,
            })
            .collect();
        assert_eq!(ids.last(), Some(&12), "the newest item is there");
        assert_eq!(page.queued.len(), 4, "every queued reply is listed");
        assert!(page.queued_cut > 0);
        assert!(wire_len(&page) <= super::super::FRAME_LIMIT);
    }

    #[test]
    fn an_answer_that_is_no_page_is_refused() {
        assert!(PhoneThreadPage::of_wire(json!({"rows": []})).is_err());
        let (rows, more) = rows_of_wire(json!({"rows": [row(2)], "more": true})).unwrap();
        assert_eq!(rows[0].number, 2);
        assert!(more);
        assert!(!serde_json::to_string(&rows).unwrap().contains("secret"));
    }

    /// A guest's coming and going names its bot on the phone as on the
    /// desktop (PRD bot-to-bot-talk 3); any other notice's detail, which can
    /// hold a path, stays on the Mac.
    #[test]
    fn a_guest_notice_names_its_bot_and_no_other_detail_leaves() {
        let wire = page(json!([
            {"kind": "notice", "id": 5, "notice": "guest_joined", "agent": null, "detail": "b2"},
            {"kind": "notice", "id": 6, "notice": "turn_failed", "agent": null, "detail": "/secret/log.txt"},
        ]));
        let shown = serde_json::to_value(PhoneThreadPage::of_wire(wire).unwrap()).unwrap();
        assert_eq!(shown["items"][0]["detail"], json!("b2"));
        assert!(shown["items"][1].get("detail").is_none());
    }
}

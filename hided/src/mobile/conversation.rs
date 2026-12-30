//! An agent's conversation on the phone: the 대화 half of its detail.
//!
//! Claude Code and Codex draw in the terminal's alternate screen, so the terminal
//! keeps no scrollback for their panes and a read of the pane holds only the screen.
//! The whole conversation is in the agent's own records, found from the session
//! the engine reports for the pane and read with the thread reader every
//! conversation screen reads (`hide_session::thread`), on this Mac only: an SSH
//! device's records are on that device, so its detail shows the terminal alone.
//! A pane with no reported session shows the terminal too, because the newest
//! record in its folder may be a neighbour's.
//!
//! A page is the newest [`PAGE_MESSAGES`] messages, with the work between them,
//! of the thread pages read back from the session's end; the rest of the last
//! thread page read waits here for the phone's pull, and the page before it is
//! read once that runs out. What the agent appends is read forward from where
//! the phone's content ends, so a record of any size costs what it adds.
//!
//! What leaves hided is chosen per phone ([`Form`]): a phone that reads the
//! thread is sent its updates with every tool call stripped to its kind, its
//! state, when it ran, its question and opaque tokens (`redact`), so the phone
//! folds and counts the work with the desktop's own rule while commands, paths,
//! diffs and output stay on this Mac; an older phone is sent the operator's and
//! the agent's words alone, as before. The kind and start of a running command
//! and the cut command a permission waits on come from `super::calls`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use hide_agent_adapter::AccountKey;
use hide_core::engine::{EngineHandle, PaneSessionKind};
use hide_core::recover::lock;
use hide_session::thread::{
    HideCall, LetterAnswer, ThreadCursor, ThreadRead, ThreadRequest, read_pane_thread,
};
use hide_session::{Accounts, Agent, SessionIdentity};
use serde_json::{Map, Value, json};

use super::pane::PaneError;
use hide_core::agent_state::phone::FRAME_LIMIT;
use hide_core::{FoundWords, RecordHit, RecordUnread};

/// The messages one page carries at most: the operator's and the agent's.
pub const PAGE_MESSAGES: usize = 30;
/// The updates one page carries at most, the work between its messages
/// included.
const PAGE_UPDATES: usize = 600;
/// The bytes one frame's updates and parts take at most as the phone is sent
/// them, escapes included: a page, older or newest, stops short of it, and an
/// append past it reads the newest page anew, whose rest waits for the pull.
/// One update with its part never reaches it ([`ITEM_BYTES`]), so every page
/// carries at least one and nothing is passed over.
const FRAME_BYTES: usize = 160 * 1024;
/// The independent memory budgets for pending calls and orphaned results.
const REPLY_HISTORY_BYTES: usize = 160 * 1024;
/// The most bytes one update and its part take as sent, with its id and the
/// part's key: a message's words at six bytes a character escaped
/// (`\u0001`) and its marks, a call within [`CALL_BYTES`], or a Hide call's
/// few fields with its part, whose body is cut as a message is.
const ITEM_BYTES: usize = 6 * MESSAGE_CHARS + 24 * 1024;
/// The most bytes one call takes as sent: past it the call leaves out its
/// changes, then its input and places, and says it was cut
/// (`_meta.hide.truncated`), keeping its kind, state, time, question and
/// answers, which [`META_BYTES`] bounds.
const CALL_BYTES: usize = 96 * 1024;
/// The characters an id the phone is sent as written keeps at most (a
/// call's, a message's); a longer one is sent as its token, the same for the
/// same id, so the phone still joins what shares it.
const ID_CHARS: usize = 128;
/// The most bytes a call's marks take: its questions' words, choices' names
/// and ids, its answers and the answers a later page keyed, each escaped.
const META_BYTES: usize = QUESTIONS
    * (6 * (QUESTION_CHARS + 1) + QUESTIONS * (6 * (CHOICE_CHARS + 1) + 3) + 64)
    + QUESTIONS * (6 * (ANSWER_CHARS + 1) + 3)
    + QUESTIONS * (6 * (ANSWER_CHARS + 1) + 64)
    + 256;
/// The most bytes a call's fields beside its marks take once its changes,
/// input and places are left out: its kind, state, title and id.
const CALL_FIELDS_BYTES: usize = 6 * (ID_CHARS + 1) + 4 * 6 * (NAME_CHARS + 1) + 256;
/// The most bytes a part takes: a body or an intent cut as a message is, and
/// every other field a name.
const PART_BYTES: usize = 6 * (MESSAGE_CHARS + 1) + 8 * 6 * (NAME_CHARS + 1) + 512;
/// An update's id and the part's key with their punctuation.
const WRAP_BYTES: usize = 64 + 6 * (ID_CHARS + 1);
/// The characters a name the phone is sent keeps (a letter's sender or
/// addressee, a session's), a question's words, one of its choices, one
/// answer, and a letter's summary line; past each the rest is cut and `…`
/// says so.
const NAME_CHARS: usize = 128;
const QUESTION_CHARS: usize = 500;
const CHOICE_CHARS: usize = 100;
const ANSWER_CHARS: usize = 200;
const SUMMARY_CHARS: usize = 500;
/// The questions of one call, and the choices of one question, the phone is
/// sent at most: the reader's own bound.
const QUESTIONS: usize = 8;
/// The bytes the frame's other fields take at most: its type, device, pane,
/// state, mode, cursors and running call.
const FRAME_REST_BYTES: usize = 4 * 1024;
/// One placed session at most: its name and where it runs.
const SESSION_BYTES: usize = 6 * (NAME_CHARS + 1) + 512;
/// Headroom for one reply's addressee and its placement, including escapes.
const REPLY_ADDRESSEE_BYTES: usize = (6 * NAME_CHARS + 2) + SESSION_BYTES;
const _: () = assert!(ITEM_BYTES < FRAME_BYTES);
const _: () = assert!(FRAME_BYTES + SESSIONS * SESSION_BYTES + FRAME_REST_BYTES <= FRAME_LIMIT);
// A call cut to its marks fits its bound, and every kind of item fits one:
// a call, a message with its marks, a Hide call with its part.
const _: () = assert!(META_BYTES + CALL_FIELDS_BYTES <= CALL_BYTES);
const _: () = assert!(CALL_BYTES + WRAP_BYTES <= ITEM_BYTES);
const _: () = assert!(
    6 * (MESSAGE_CHARS + 1)
        + 6 * (2 * NAME_CHARS + SUMMARY_CHARS + ID_CHARS + 4)
        + 512
        + WRAP_BYTES
        <= ITEM_BYTES
);
const _: () =
    assert!(CALL_FIELDS_BYTES + PART_BYTES + 2 * WRAP_BYTES + REPLY_ADDRESSEE_BYTES <= ITEM_BYTES);
/// The most bytes an item's cut mark takes: its kind, state and kind of
/// update as names, its ids, its time and the words that say it was cut.
const MARK_BYTES: usize = 3 * 6 * (NAME_CHARS + 1) + 2 * 6 * (ID_CHARS + 1) + 256;
const _: () = assert!(MARK_BYTES + WRAP_BYTES <= ITEM_BYTES);
/// The thread pages one page or one catch-up reads at most; a longer
/// catch-up starts over from the newest page.
const READS_PER_PAGE: usize = 8;
/// The forward pages a pull reads at most to prove what it serves of the
/// pages read before: a page read backwards ([`THREAD_PAGE_BYTES`]) is this
/// many forward pages ([`THREAD_TAIL_BYTES`]) and one more, which the marks
/// of earlier proofs shorten. Past it the pull is refused and the newest page
/// read anew.
///
/// [`THREAD_PAGE_BYTES`]: hide_session::thread::THREAD_PAGE_BYTES
/// [`THREAD_TAIL_BYTES`]: hide_session::thread::THREAD_TAIL_BYTES
const PROOF_READS: usize = 2
    * (hide_session::thread::THREAD_PAGE_BYTES / hide_session::thread::THREAD_TAIL_BYTES) as usize
    + 1;
/// The messages after a found one its page holds at most.
const AFTER_HIT: usize = 8;
/// The thread pages the read of one picture goes back through at most.
const PICTURE_READS: usize = 64;
/// The characters one message carries; the rest is cut and marked.
pub const MESSAGE_CHARS: usize = hide_session::thread::TEXT_LIMIT_CHARS;
/// The tokens one tool call is sent at most (its input's words, its places
/// and its changed lines); past it the call keeps its kind and places and
/// leaves its changes out, so the phone says the file changed, not by how
/// much.
const CALL_TOKENS: usize = 2_000;
/// How deep and how wide a call's input is read for tokens.
const INPUT_DEPTH: usize = 3;
const INPUT_ITEMS: usize = 32;
/// The sessions a page names that are placed for the phone at most.
const SESSIONS: usize = 64;

const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// What a phone is sent of the conversation, by what its bundle reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Form {
    /// An older bundle: the operator's and the agent's words as messages.
    Messages,
    /// A bundle that draws the thread with the desktop's rows: its updates,
    /// stripped (its `open` says `thread`).
    Thread,
    /// A thread bundle that also draws where background work failed (its
    /// `open` says `background_end` too): a failed end is sent as its kind
    /// and result alone. Another bundle is sent no end, which it would count
    /// as one of the run's calls.
    ThreadEnds,
    /// A thread bundle that also draws a turn's end line (its `open` says
    /// `turn_end` too, beside `background_end`): a turn cut short is sent as
    /// its mark. An older thread bundle is sent the operator's stop as the
    /// `interrupted` words it drew, and no refusal, which it never drew.
    ThreadTurnEnds,
}

impl Form {
    /// What the phone's `open` says its bundle draws: `thread`, and with it
    /// `background_end` and `turn_end`; a field it leaves out is a thing it
    /// does not draw.
    pub fn of(open: &Value) -> Self {
        let says = |key: &str| open.get(key).and_then(Value::as_bool) == Some(true);
        match (says("thread"), says("background_end"), says("turn_end")) {
            (true, true, true) => Self::ThreadTurnEnds,
            (true, true, false) => Self::ThreadEnds,
            (true, false, _) => Self::Thread,
            (false, _, _) => Self::Messages,
        }
    }

    /// It draws where background work failed.
    fn draws_background_ends(self) -> bool {
        matches!(self, Self::ThreadEnds | Self::ThreadTurnEnds)
    }
}

/// One update of the thread as it was read, by the name the phone keeps it
/// under: ids grow with what is appended and shrink with each older page,
/// so they stay in order whatever page brought them.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: u64,
    update: Value,
}

#[cfg(test)]
impl Entry {
    pub fn new(id: u64, update: Value) -> Self {
        Self { id, update }
    }
}

/// What a frame carries of some entries, as `form` says.
#[derive(Debug, Default, PartialEq)]
pub struct Page {
    /// Oldest first.
    pub entries: Vec<Entry>,
    /// The cursor for the page before this one; `None` at the start.
    pub before: Option<u64>,
    /// The Hide parts of the entries' calls, by tool call id.
    pub parts: BTreeMap<String, HideCall>,
    /// Internal ledger evidence for replies whose results were on a later
    /// page already sent. These results are never sent as another update.
    pub reply_completions: Vec<Value>,
    /// On an append, the id of the first entry the phone holds that the live
    /// page read otherwise this time: the phone drops it and every later one
    /// before taking `entries` (`Form::Thread` only).
    pub drop_from: Option<u64>,
}

/// Which session a pane's agent writes, as the engine reports it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Source {
    agent: Agent,
    identity: SessionIdentity,
    cwd: Option<String>,
    /// The background session the conversation went on in, which is read in
    /// place of the session its agent reports.
    continued_in: Option<String>,
}

impl Source {
    /// The same session, its conversation read where the core says it went
    /// on (`hide_core::PaneConversation`).
    pub fn read_in(self, background: Option<String>) -> Self {
        Self {
            continued_in: background,
            ..self
        }
    }

    /// The session as its agent reported it, the native session its
    /// registration keeps: whose letters the conversation's replies are.
    pub fn session(&self) -> String {
        match &self.identity {
            SessionIdentity::Id(id) => id.clone(),
            SessionIdentity::Path(path) => path.to_string_lossy().into_owned(),
        }
    }

    /// The conversation as its pane's row names it (`PhoneAgent::session`):
    /// the agent's own session's, also while it goes on in the background
    /// one, since it is one conversation and the row says so too.
    pub fn name(&self) -> Option<String> {
        super::projection::conversation_name(&self.session())
    }

    /// The thread of this session, read in `account`.
    pub fn thread_request(&self, account: AccountKey) -> ThreadRequest {
        let (reference_kind, reference_value) = match (&self.continued_in, &self.identity) {
            (Some(id), _) | (None, SessionIdentity::Id(id)) => ("id", id.clone()),
            (None, SessionIdentity::Path(path)) => ("path", path.to_string_lossy().into_owned()),
        };
        ThreadRequest {
            agent: self.agent,
            reference_kind: reference_kind.to_owned(),
            reference_value,
            cwd: self.cwd.clone(),
            account,
            read: ThreadRead::Newest,
        }
    }
}

/// The pane's session; `None` when its agent has no conversation reader or
/// reported no session.
pub fn source(engine: &EngineHandle, pane_id: &str) -> Result<Option<Source>, PaneError> {
    let (cwd, session) =
        engine
            .pane_session(pane_id, TIMEOUT)
            .map_err(|error| match error.code() {
                Some(code) if code.contains("not_found") => PaneError::Gone,
                _ => PaneError::Unavailable(error.to_string()),
            })?;
    let Some(session) = session else {
        return Ok(None);
    };
    let Some(agent) = Agent::from_kind(&session.agent)
        .and_then(|agent| agent.adapter().conversation)
        .filter(|format| hide_session::thread::reads(*format))
    else {
        return Ok(None);
    };
    let identity = match session.kind {
        PaneSessionKind::Id => SessionIdentity::id(session.value),
        PaneSessionKind::Path => SessionIdentity::path(session.value),
    };
    Ok(Some(Source {
        agent,
        identity,
        cwd,
        continued_in: None,
    }))
}

/// Why a conversation could not be read: the session has written nothing
/// yet, or a named refusal of the thread reader.
#[derive(Debug, Eq, PartialEq)]
pub enum ReadError {
    Empty,
    Refused(String),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => formatter.write_str("conversation_empty"),
            Self::Refused(reason) => formatter.write_str(reason),
        }
    }
}

fn refused(refusal: hide_session::ReadRefusal) -> ReadError {
    match refusal.reason() {
        "session_file_missing" | "thread_records_unreadable" => ReadError::Empty,
        reason => ReadError::Refused(reason.to_owned()),
    }
}

/// The thread of one session, read in one account.
#[derive(Clone, Debug)]
struct Reader {
    accounts: Accounts,
    request: ThreadRequest,
}

impl Reader {
    fn of(accounts: &Accounts, account: &AccountKey, source: &Source) -> Result<Self, ReadError> {
        Ok(Self {
            accounts: accounts.reading(source.agent, account).map_err(refused)?,
            request: source.thread_request(account.clone()),
        })
    }

    fn read(&self, read: ThreadRead) -> Result<hide_session::thread::ThreadPage, ReadError> {
        let request = ThreadRequest {
            read,
            ..self.request.clone()
        };
        #[cfg(test)]
        tests::READS.set(tests::READS.get() + 1);
        read_pane_thread(&self.accounts, &request).map_err(refused)
    }
}

/// What waits for the phone's pull: the older updates of the last thread
/// page read, and the thread page before them.
#[derive(Debug)]
struct Older {
    held: Vec<Value>,
    /// Where the source reads on from, by the place in `held` it reads at,
    /// in order and starting at 0: what a pull serves of `held` is read again
    /// from the last mark at or before it, so a source replaced or rewound
    /// since is never sent from what was read of it before.
    marks: Vec<(usize, ThreadCursor)>,
    /// The source read otherwise than `held` says: every pull is refused and
    /// the next poll reads the newest page anew.
    stale: bool,
    before: Option<ThreadCursor>,
    /// The id the next older entry takes.
    next_id: u64,
    /// The id of the oldest entry the phone was sent, the cursor its pull
    /// names.
    oldest: Option<u64>,
    /// Results already sent without their calls, within a separate byte
    /// budget. Entry ids let a live rewrite discard results it invalidated.
    answers: BTreeMap<u64, (String, LetterAnswer, usize)>,
}

impl Older {
    fn remember_answers(&mut self, page: &Page) {
        if let Some(first) = page.drop_from {
            self.answers.retain(|entry, _| *entry < first);
        }
        let calls = calls_on_page(&page.entries);
        let mut bytes: usize = self.answers.values().map(|(_, _, size)| size).sum();
        for entry in &page.entries {
            let Some(id) = entry.update["toolCallId"]
                .as_str()
                .filter(|id| !calls.contains(id))
            else {
                continue;
            };
            if !matches!(
                entry.update["status"].as_str(),
                Some("completed" | "failed")
            ) {
                continue;
            }
            let Some(answer) = LetterAnswer::of(&entry.update) else {
                continue;
            };
            let name_bytes = match &answer {
                LetterAnswer::Addressed(name) => name.len(),
                _ => 0,
            };
            let size =
                std::mem::size_of::<(u64, String, LetterAnswer, usize)>() + id.len() + name_bytes;
            if size > REPLY_HISTORY_BYTES {
                continue;
            }
            if let Some((_, _, replaced)) =
                self.answers.insert(entry.id, (id.to_owned(), answer, size))
            {
                bytes -= replaced;
            }
            bytes += size;
            while bytes > REPLY_HISTORY_BYTES
                && let Some((_, (_, _, size))) = self.answers.pop_first()
            {
                bytes -= size;
            }
        }
    }

    fn answer_replies(&mut self, page: &mut Page) {
        let calls = calls_on_page(&page.entries);
        let mut completions = Vec::new();
        self.answers.retain(|_, (id, answer, _)| {
            if !calls.contains(id.as_str()) {
                return true;
            }
            let Some(part) = page.parts.get_mut(id) else {
                return false;
            };
            completions.extend(answer.recover_reply(id, part));
            false
        });
        page.reply_completions = completions;
    }
}

fn calls_on_page(entries: &[Entry]) -> BTreeSet<&str> {
    entries
        .iter()
        .filter(|entry| entry.update["sessionUpdate"] == "tool_call")
        .filter_map(|entry| entry.update["toolCallId"].as_str())
        .collect()
}

/// The id the first entry of a conversation takes: room for 2^52 older
/// entries below and as many appended above, all safe as JavaScript numbers.
const FIRST_ID: u64 = 1 << 52;

/// What the agent appended since the last poll.
#[derive(Debug, PartialEq)]
pub enum Tail {
    Entries(Page),
    /// The session was replaced or rewound, or ran too far ahead: read it anew.
    Reset,
}

/// One pane's open conversation.
#[derive(Debug)]
pub struct Transcript {
    source: Source,
    reader: Reader,
    form: Form,
    /// Where what the phone holds ends (`Form::Messages`, which reads on
    /// from there).
    end: ThreadCursor,
    /// The live page (`Form::Thread`), read again from its start on every
    /// poll as the desktop's live page is, so a record that changes how an
    /// earlier one of the page reads (an answer to the page's question, a
    /// result paired at its turn's end) reaches the phone.
    live: Live,
    /// The id the next appended entry takes.
    next_id: u64,
    /// The newest message the phone was sent as words (`Form::Messages`),
    /// which an appended record may continue.
    newest: Option<MessageKey>,
    older: Arc<Mutex<Older>>,
    /// Opened around a found message rather than at the session's end, so
    /// it follows nothing.
    apart: bool,
    /// The agent's newest words read, whole as their record holds them; empty
    /// before it said any.
    said: Option<String>,
}

/// Where the live page starts and what the phone was sent of it.
#[derive(Debug)]
struct Live {
    start: ThreadCursor,
    /// The updates at the page's start that wait for the phone's pull
    /// rather than being sent with it.
    held: usize,
    /// What the phone holds of the rest, in order.
    sent: Vec<Entry>,
    /// Unfinished replies the phone was sent, keyed by their entry ids so
    /// the oldest can go first even when a page of older work is fetched.
    /// Its byte budget is separate from the frame and its placements.
    replies: BTreeMap<u64, (String, HideCall, usize)>,
}

impl Live {
    fn remember_replies(&mut self, page: &Page) {
        let ended: BTreeSet<_> = page
            .entries
            .iter()
            .map(|entry| &entry.update)
            .chain(&page.reply_completions)
            .filter(|update| {
                update["sessionUpdate"] == "tool_call_update"
                    && matches!(update["status"].as_str(), Some("completed" | "failed"))
            })
            .filter_map(|update| update["toolCallId"].as_str())
            .collect();
        self.replies.retain(|entry_id, (call, _, _)| {
            page.drop_from.is_none_or(|first| *entry_id < first) && !ended.contains(call.as_str())
        });
        let mut bytes: usize = self.replies.values().map(|(_, _, bytes)| bytes).sum();
        for entry in &page.entries {
            let Some(id) = entry.update["toolCallId"].as_str() else {
                continue;
            };
            if entry.update["sessionUpdate"] != "tool_call" || ended.contains(id) {
                continue;
            }
            let Some(
                part @ HideCall::Letter {
                    to: None,
                    reply_to: Some(original),
                    intent: Some(intent),
                    body,
                    letter_kind,
                },
            ) = page.parts.get(id)
            else {
                continue;
            };
            let size = std::mem::size_of::<(u64, String, HideCall, usize)>()
                + id.len()
                + original.len()
                + intent.len()
                + letter_kind.as_ref().map_or(0, String::len)
                + body.as_ref().map_or(0, String::len);
            if size > REPLY_HISTORY_BYTES {
                continue;
            }
            self.replies
                .insert(entry.id, (id.to_owned(), part.clone(), size));
            bytes += size;
            while bytes > REPLY_HISTORY_BYTES
                && let Some((_, (_, _, removed))) = self.replies.pop_first()
            {
                bytes -= removed;
            }
        }
    }
}

/// Which message an update belongs to, as `threadLines` joins chunks.
#[derive(Clone, Debug, Eq, PartialEq)]
struct MessageKey {
    kind: String,
    message: Option<String>,
    origin: Option<String>,
}

fn message_key(update: &Value) -> Option<MessageKey> {
    let kind = update["sessionUpdate"].as_str()?;
    matches!(kind, "user_message_chunk" | "agent_message_chunk").then(|| MessageKey {
        kind: kind.to_owned(),
        message: update["messageId"].as_str().map(str::to_owned),
        origin: update["_meta"]["hide"]["origin"]
            .as_str()
            .map(str::to_owned),
    })
}

fn updates_of(page: &hide_session::thread::ThreadPage) -> Vec<Value> {
    page.updates
        .iter()
        .filter_map(|update| serde_json::to_value(update).ok())
        .collect()
}

/// The newest words of the agent in `updates`, a page as its record was
/// read; `whole` when it is the record from its start, where none says the
/// agent said nothing yet.
fn last_said(updates: &[Value], whole: bool) -> Option<String> {
    updates
        .iter()
        .rev()
        .find(|update| update["sessionUpdate"] == "agent_message_chunk")
        .map(Value::to_string)
        .or_else(|| whole.then(String::new))
}

/// Where a full page starts in `updates` (oldest first), or `None` while they
/// do not fill one: [`PAGE_MESSAGES`] messages, [`PAGE_UPDATES`] updates, or
/// [`FRAME_BYTES`] as the phone is sent them, past the newest update.
fn page_start(updates: &[Value], parts: &BTreeMap<String, HideCall>) -> Option<usize> {
    let mut messages = 0;
    let mut bytes = 0;
    for (taken, update) in updates.iter().rev().enumerate() {
        let is_message = message_key(update).is_some();
        let size = sent_len(update, parts);
        if taken == PAGE_UPDATES
            || (is_message && messages == PAGE_MESSAGES)
            || (taken > 0 && bytes + size > FRAME_BYTES)
        {
            return Some(updates.len() - taken);
        }
        messages += usize::from(is_message);
        bytes += size;
    }
    None
}

/// One update as the phone is sent it, with the part its call made, keyed
/// as the phone joins it.
struct Sent {
    update: Value,
    part: Option<(String, Value)>,
}

impl Sent {
    /// `update` as the phone is sent it: the one place an item is measured,
    /// so a page, a catch-up and a frame count the same bytes. Past
    /// [`ITEM_BYTES`] it leaves as its cut mark.
    /// What it is sent follows what its bundle draws (`form`).
    fn of(update: &Value, parts: &BTreeMap<String, HideCall>, form: Form) -> Option<Self> {
        // A part goes with its call, and again with the call's finished answer,
        // which may name what the call made a poll later (a spawn's agent, a
        // reply's addressee): the phone takes the newer part by its id.
        let carries = update["sessionUpdate"] == "tool_call"
            || (update["sessionUpdate"] == "tool_call_update"
                && matches!(update["status"].as_str(), Some("completed" | "failed")));
        let part = carries
            .then(|| update["toolCallId"].as_str())
            .flatten()
            .and_then(|id| parts.get(id).map(|part| (wire_id(id), redact_part(part))));
        Some(
            Self {
                update: redact(update, parts, form)?,
                part,
            }
            .fit(),
        )
    }

    /// The bytes it takes in a frame of the thread, as `fields` lays it:
    /// `{"id":…,"update":…},`, and its part as `"<call id>":…,`.
    fn len(&self) -> usize {
        json!({"id": u64::MAX, "update": self.update})
            .to_string()
            .len()
            + 1
            + self.part.as_ref().map_or(0, |(id, part)| {
                json!({id: part}).to_string().len() + unaddressed_room(part)
            })
    }

    /// Itself within [`ITEM_BYTES`], or past them its cut mark: its kind,
    /// ids, state and time, words that say it was cut and no part, which
    /// [`MARK_BYTES`] bounds. Every field is capped before it gets here, so
    /// this holds the bound whatever a record carries next.
    fn fit(self) -> Self {
        if self.len() <= ITEM_BYTES {
            return self;
        }
        let update = &self.update;
        let mut out = Map::new();
        for key in ["sessionUpdate", "kind", "status"] {
            if let Some(word) = update[key].as_str() {
                out.insert(key.to_owned(), json!(cut(word, NAME_CHARS)));
            }
        }
        for key in ["messageId", "toolCallId"] {
            if let Some(id) = update[key].as_str() {
                out.insert(key.to_owned(), json!(wire_id(id)));
            }
        }
        if update["content"].is_object() {
            out.insert("content".to_owned(), json!({"type": "text", "text": "…"}));
        }
        if update["entries"].is_array() {
            out.insert("entries".to_owned(), json!([]));
        }
        let mut hide = json!({"truncated": true});
        if let Some(at) = update["_meta"]["hide"]["at_ms"].as_u64() {
            hide["at_ms"] = json!(at);
        }
        out.insert("_meta".to_owned(), json!({"hide": hide}));
        Self {
            update: Value::Object(out),
            part: None,
        }
    }
}

/// The bytes an update takes in a frame of the thread, with the part its
/// call made: an older phone's words take no more than the thread's pieces
/// of them, and a bundle sent no background end takes no more than one sent
/// it, so the same count bounds its frame; a turn's end counts the larger
/// of its mark and the words an older bundle is sent for it.
fn sent_len(update: &Value, parts: &BTreeMap<String, HideCall>) -> usize {
    let len = |form| Sent::of(update, parts, form).map_or(0, |sent| sent.len());
    if update["_meta"]["hide"]["turn_end"].is_null() {
        len(Form::ThreadTurnEnds)
    } else {
        len(Form::ThreadTurnEnds).max(len(Form::Thread))
    }
}

/// The bytes `entries` and their parts take in a frame of the thread.
fn entries_len(entries: &[Entry], parts: &BTreeMap<String, HideCall>) -> usize {
    entries
        .iter()
        .map(|entry| sent_len(&entry.update, parts))
        .sum()
}

impl Transcript {
    /// Finds the conversation and reads its newest page, in `account` alone,
    /// the one the core says the pane's agent runs in (PRD agent-profiles
    /// D-03, D-36, B19), among those the node registered.
    pub fn open(
        accounts: &Accounts,
        account: &AccountKey,
        source: Source,
        form: Form,
    ) -> Result<(Self, Page), ReadError> {
        let reader = Reader::of(accounts, account, &source)?;
        let newest = reader.read(ThreadRead::Newest)?;
        let read = updates_of(&newest);
        Self::holding(source, reader, form, read, &newest, false)
    }

    /// The conversation whose newest updates are `read`, of the thread page
    /// `newest`, and its first page.
    fn holding(
        source: Source,
        reader: Reader,
        form: Form,
        read: Vec<Value>,
        newest: &hide_session::thread::ThreadPage,
        apart: bool,
    ) -> Result<(Self, Page), ReadError> {
        let end = newest.end.clone();
        let said = last_said(&read, newest.before.is_none()).filter(|_| !apart);
        let (live_start, newest_len) = (newest.start.clone(), read.len());
        let older = Arc::new(Mutex::new(Older {
            held: read,
            marks: vec![(0, newest.start.clone())],
            stale: false,
            before: newest.before.clone(),
            next_id: FIRST_ID - 1,
            oldest: None,
            answers: BTreeMap::new(),
        }));
        let mut open = Self {
            source,
            reader,
            form,
            end,
            live: Live {
                start: live_start,
                held: 0,
                sent: Vec::new(),
                replies: BTreeMap::new(),
            },
            next_id: FIRST_ID,
            newest: None,
            older,
            apart,
            said,
        };
        let page = open.pager().page(None)?;
        open.newest = page
            .entries
            .iter()
            .rev()
            .find_map(|entry| message_key(&entry.update));
        // The live page is the newest thread page; a short one's first page
        // also took updates of the pages before it, which are not live.
        let sent = page.entries.len().min(newest_len);
        open.live.held = newest_len - sent;
        open.live.sent = page.entries[page.entries.len() - sent..].to_vec();
        open.remember_replies(&page);
        Ok((open, page))
    }

    /// Searches the session `source` names whole for `term`, by a window's
    /// find's own rule.
    pub fn find(
        accounts: &Accounts,
        account: &AccountKey,
        source: &Source,
        term: &str,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<FoundWords<RecordHit>, ReadError> {
        let reader = Reader::of(accounts, account, source)?;
        Ok(hide_core::find_in_record(
            |read| {
                reader.read(read).map_err(|error| match error {
                    ReadError::Refused(reason) if reason == "thread_cursor_stale" => {
                        RecordUnread::Replaced
                    }
                    _ => RecordUnread::Unavailable,
                })
            },
            term,
            cancel,
        ))
    }

    /// The conversation around `hit`, in place of its newest page: up to
    /// [`AFTER_HIT`] messages after the one found, and as many before it as
    /// fill a page, whose pulls go on from there. It follows nothing the
    /// agent writes ([`Transcript::apart`]). Answers the found update's
    /// entry id too.
    pub fn open_at(
        accounts: &Accounts,
        account: &AccountKey,
        source: Source,
        form: Form,
        hit: &RecordHit,
    ) -> Result<(Self, Page, u64), ReadError> {
        let reader = Reader::of(accounts, account, &source)?;
        let found = reader.read(hit.read.clone())?;
        let mut held = updates_of(&found);
        if hit.update >= held.len() {
            return Err(ReadError::Refused("thread_cursor_stale".to_owned()));
        }
        // As many messages after it as leave the found one on the page.
        let parts = hide_core::thread_page_parts(&held, &BTreeMap::new());
        let mut ends = held
            .iter()
            .enumerate()
            .skip(hit.update + 1)
            .filter(|(_, update)| message_key(update).is_some())
            .map(|(at, _)| at + 1)
            .take(AFTER_HIT)
            .collect::<Vec<_>>();
        ends.insert(0, hit.update + 1);
        let end = ends
            .into_iter()
            .rfind(|end| page_start(&held[..*end], &parts).is_none_or(|start| start <= hit.update))
            .unwrap_or(hit.update + 1);
        held.truncate(end);
        let id = FIRST_ID - (end - hit.update) as u64;
        let (open, page) = Self::holding(source, reader, form, held, &found, true)?;
        Ok((open, page, id))
    }

    /// The session and what its agent last said, whole: what a phone's words
    /// were said after ([`Self::said_last`]). None around a found message.
    pub fn said(&self) -> Option<String> {
        self.said
            .as_ref()
            .map(|said| format!("{}\n{said}", self.source.session()))
    }

    /// The same of the session `source` names, read now.
    pub fn said_last(
        accounts: &Accounts,
        account: &AccountKey,
        source: &Source,
    ) -> Result<Option<String>, ReadError> {
        let newest = Reader::of(accounts, account, source)?.read(ThreadRead::Newest)?;
        Ok(last_said(&updates_of(&newest), newest.before.is_none())
            .map(|said| format!("{}\n{said}", source.session())))
    }

    /// It stands apart from the session's end, around a found message.
    pub fn apart(&self) -> bool {
        self.apart
    }

    /// The picture of the operator's own that the phone was sent as `name`
    /// ([`picture_name`]) in the session `source` names, read again from the
    /// record, newest page first: a phone holds so few messages that it is
    /// near the end. `None` past [`PICTURE_READS`] pages, or once the record
    /// no longer holds it.
    pub fn picture(
        accounts: &Accounts,
        account: &AccountKey,
        source: &Source,
        name: &str,
    ) -> Result<Option<Vec<u8>>, ReadError> {
        let reader = Reader::of(accounts, account, source)?;
        let mut next = Some(ThreadRead::Newest);
        for _ in 0..PICTURE_READS {
            let Some(read) = next else { break };
            let page = reader.read(read)?;
            let updates = updates_of(&page);
            let found = updates
                .iter()
                .find(|update| picture_name(update).as_deref() == Some(name))
                .and_then(picture_data)
                .and_then(|data| STANDARD.decode(data).ok());
            if found.is_some() {
                return Ok(found);
            }
            next = page.before.map(ThreadRead::Before);
        }
        Ok(None)
    }

    pub fn source(&self) -> &Source {
        &self.source
    }

    pub fn form(&self) -> Form {
        self.form
    }

    /// What reads the page before a cursor, apart from the transcript, so it
    /// can run while the transcript keeps polling.
    pub fn pager(&self) -> Pager {
        Pager {
            reader: self.reader.clone(),
            older: Arc::clone(&self.older),
            form: self.form,
        }
    }

    /// Remember unfinished replies in the page the phone is about to hold.
    /// An older pull can carry a call whose result has yet to reach the live page.
    pub(super) fn remember_replies(&mut self, page: &Page) {
        if self.form != Form::Messages {
            self.live.remember_replies(page);
        }
    }

    /// What changed since the last read.
    pub fn poll(&mut self) -> Result<Tail, ReadError> {
        if lock(&self.older).stale {
            return Ok(Tail::Reset);
        }
        if self.apart {
            return Ok(Tail::Entries(Page::default()));
        }
        match self.form {
            Form::Messages => self.poll_on(),
            Form::Thread | Form::ThreadEnds | Form::ThreadTurnEnds => self.poll_live(),
        }
    }

    /// The live page read again from its start once the record grew: what
    /// it reads as the phone was sent is kept, the rest is sent again under
    /// new ids with the id it starts at (`Page::drop_from`), and a page that
    /// filled rolls on to the next, at most [`READS_PER_PAGE`] reads before
    /// the newest page is read anew. An idle poll reads only past the end,
    /// as an older phone's does.
    fn poll_live(&mut self) -> Result<Tail, ReadError> {
        let probe = match self.reader.read(ThreadRead::From(self.end.clone())) {
            Ok(page) => page,
            Err(ReadError::Refused(reason)) if reason == "thread_cursor_stale" => {
                return Ok(Tail::Reset);
            }
            Err(error) => return Err(error),
        };
        if (probe.updates.is_empty() && !probe.more) || self.still_open(&probe) == Some(true) {
            self.end = probe.end;
            return Ok(Tail::Entries(Page::default()));
        }
        let mut entries = Vec::new();
        let mut parts = BTreeMap::<String, HideCall>::new();
        let mut drop_from = None;
        for _ in 0..READS_PER_PAGE {
            let page = match self.reader.read(ThreadRead::From(self.live.start.clone())) {
                Ok(page) => page,
                Err(ReadError::Refused(reason)) if reason == "thread_cursor_stale" => {
                    return Ok(Tail::Reset);
                }
                Err(error) => return Err(error),
            };
            let read = updates_of(&page);
            // The page's start is fixed: fewer updates than it held for the
            // phone's pull means it is not the page the phone was sent.
            if let Some(said) = last_said(&read, false) {
                self.said = Some(said);
            }
            let Some(rest) = read.get(self.live.held..) else {
                return Ok(Tail::Reset);
            };
            let kept = rest
                .iter()
                .zip(&self.live.sent)
                .take_while(|(update, entry)| **update == entry.update)
                .count();
            if let Some(changed) = self.live.sent.get(kept) {
                drop_from.get_or_insert(changed.id);
                self.live.sent.truncate(kept);
            }
            let fresh = rest[kept..].to_vec();
            // The raw page and the unfinished replies from earlier pages
            // let a completion revise a part under its original call id.
            let earlier = self
                .live
                .replies
                .values()
                .map(|(id, part, _)| (id.clone(), part.clone()))
                .chain(parts.iter().map(|(id, part)| (id.clone(), part.clone())))
                .collect();
            let mut found = hide_core::thread_page_parts(&read, &earlier);
            let changed: BTreeSet<_> = fresh
                .iter()
                .filter_map(|update| update["toolCallId"].as_str())
                .collect();
            found.retain(|id, _| changed.contains(id.as_str()));
            parts.extend(found);
            for update in fresh {
                let entry = Entry {
                    id: self.next_id,
                    update,
                };
                self.next_id += 1;
                self.live.sent.push(entry.clone());
                entries.push(entry);
            }
            // More than one frame carries: the newest page instead, which
            // stops short of it.
            if entries_len(&entries, &parts) > FRAME_BYTES {
                return Ok(Tail::Reset);
            }
            if !page.more {
                self.end = page.end;
                let sent = Page {
                    entries,
                    parts,
                    drop_from,
                    ..Page::default()
                };
                self.remember_replies(&sent);
                {
                    let mut older = lock(&self.older);
                    if older.oldest.is_some() {
                        older.remember_answers(&sent);
                    }
                }
                return Ok(Tail::Entries(sent));
            }
            // The live page filled: the phone holds it whole, and the next
            // one starts where it ended.
            self.live.start = page.end;
            self.live.held = 0;
            self.live.sent.clear();
        }
        Ok(Tail::Reset)
    }

    /// Whether `probe`, read from the end of what the phone holds, is the one
    /// message its agent still writes into (an agent that keeps its session as
    /// rows of a database: such a message is read at every look, and the end
    /// stays before it), and if so whether the phone holds it as it is now.
    fn still_open(&self, probe: &hide_session::thread::ThreadPage) -> Option<bool> {
        if probe.more || probe.updates.is_empty() || probe.end != self.end {
            return None;
        }
        let sent = &self.live.sent;
        Some(
            !sent.is_empty()
                && sent
                    .iter()
                    .rev()
                    .zip(updates_of(probe).iter().rev())
                    .all(|(entry, update)| entry.update == *update),
        )
    }

    /// What an older phone holds read on from where it ends.
    fn poll_on(&mut self) -> Result<Tail, ReadError> {
        let mut updates = Vec::new();
        let mut parts = BTreeMap::new();
        let mut end = self.end.clone();
        let mut behind = true;
        for _ in 0..READS_PER_PAGE {
            let page = match self.reader.read(ThreadRead::From(end.clone())) {
                Ok(page) => page,
                Err(ReadError::Refused(reason)) if reason == "thread_cursor_stale" => {
                    return Ok(Tail::Reset);
                }
                Err(error) => return Err(error),
            };
            // An older phone cannot be told to drop what it was sent, so a
            // message that changed while its agent writes it is read anew
            // with the newest page.
            if updates.is_empty()
                && let Some(held) = self.still_open(&page)
            {
                return Ok(if held {
                    Tail::Entries(Page::default())
                } else {
                    Tail::Reset
                });
            }
            let read = updates_of(&page);
            let found = hide_core::thread_page_parts(&read, &parts);
            parts.extend(found);
            updates.extend(read);
            end = page.end;
            if !page.more {
                behind = false;
                break;
            }
        }
        // Still behind after every read, or more than one frame carries: the
        // newest page instead.
        let size = updates
            .iter()
            .map(|update| sent_len(update, &parts))
            .sum::<usize>();
        if behind || size > FRAME_BYTES {
            return Ok(Tail::Reset);
        }
        // An older phone holds a message whole: a record that continues the
        // one it holds changes that message, so it is read anew.
        if self.form == Form::Messages
            && let (Some(newest), Some(first)) =
                (&self.newest, updates.iter().find_map(message_key))
            && newest.message.is_some()
            && *newest == first
        {
            return Ok(Tail::Reset);
        }
        self.end = end;
        let entries = updates
            .into_iter()
            .map(|update| {
                let id = self.next_id;
                self.next_id += 1;
                Entry { id, update }
            })
            .collect::<Vec<_>>();
        if let Some(key) = entries
            .iter()
            .rev()
            .find_map(|entry| message_key(&entry.update))
        {
            self.newest = Some(key);
        }
        Ok(Tail::Entries(Page {
            entries,
            parts,
            ..Page::default()
        }))
    }
}

/// Reads older pages of one conversation.
#[derive(Clone, Debug)]
pub struct Pager {
    reader: Reader,
    older: Arc<Mutex<Older>>,
    form: Form,
}

impl Pager {
    /// The page before `cursor`, the id of the oldest entry the phone holds;
    /// a cursor other than the one this conversation last gave is refused.
    pub fn before(&self, cursor: u64) -> Result<Page, ReadError> {
        self.page(Some(cursor))
    }

    /// Whether the source still reads as `older.held` from `from` to its
    /// end, read on from the last mark at or before `from`, each page read
    /// leaving a mark where the next begins: a cursor of a source replaced
    /// or rewound since reads stale, and one rewritten past where it was
    /// read reads otherwise. Past [`PROOF_READS`] it is not proved.
    fn proves(&self, older: &mut Older, from: usize) -> Result<bool, ReadError> {
        let Some((mut at, mut cursor)) = older
            .marks
            .iter()
            .rev()
            .find(|(at, _)| *at <= from)
            .cloned()
        else {
            return Ok(false);
        };
        for _ in 0..PROOF_READS {
            let page = match self.reader.read(ThreadRead::From(cursor)) {
                Ok(page) => page,
                Err(ReadError::Refused(reason)) if reason == "thread_cursor_stale" => {
                    return Ok(false);
                }
                Err(ReadError::Empty) => return Ok(false),
                Err(error) => return Err(error),
            };
            let read = updates_of(&page);
            let same = read.len().min(older.held.len() - at);
            if read[..same] != older.held[at..at + same] {
                return Ok(false);
            }
            at += read.len();
            if at >= older.held.len() {
                return Ok(true);
            }
            if read.is_empty() && !page.more {
                return Ok(false);
            }
            cursor = page.end;
            if !older.marks.iter().any(|(mark, _)| *mark == at) {
                let place = older.marks.partition_point(|(mark, _)| *mark < at);
                older.marks.insert(place, (at, cursor.clone()));
            }
        }
        Ok(false)
    }

    fn page(&self, cursor: Option<u64>) -> Result<Page, ReadError> {
        let mut older = lock(&self.older);
        if older.stale || (cursor.is_some() && cursor != older.oldest) {
            return Err(ReadError::Refused("conversation_cursor_stale".to_owned()));
        }
        // What was read of the source before this pull is sent only once it
        // reads the same again.
        let cached = older.held.len();
        let mut reads = 0;
        let start = loop {
            let parts = hide_core::thread_page_parts(&older.held, &BTreeMap::new());
            if let Some(start) = page_start(&older.held, &parts) {
                break start;
            }
            let Some(before) = older.before.clone().filter(|_| reads < READS_PER_PAGE) else {
                break 0;
            };
            let page = self.reader.read(ThreadRead::Before(before))?;
            reads += 1;
            let mut read = updates_of(&page);
            let added = read.len();
            read.append(&mut older.held);
            older.held = read;
            for mark in &mut older.marks {
                mark.0 += added;
            }
            older.marks.insert(0, (0, page.start));
            older.before = page.before;
        };
        // The part of the page read before this pull: from where it starts.
        let from = start.max(older.held.len() - cached);
        if cursor.is_some() && from < older.held.len() && !self.proves(&mut older, from)? {
            older.stale = true;
            older.held.clear();
            older.marks.clear();
            older.answers.clear();
            older.before = None;
            older.oldest = None;
            return Err(ReadError::Refused("conversation_cursor_stale".to_owned()));
        }
        let mut parts = hide_core::thread_page_parts(&older.held, &BTreeMap::new());
        let taken = older.held.split_off(start);
        older.marks.retain(|(at, _)| *at < start);
        let calls: BTreeSet<_> = taken
            .iter()
            .filter_map(|update| update["toolCallId"].as_str())
            .collect();
        parts.retain(|id, _| calls.contains(id.as_str()));
        let first = older.next_id + 1 - taken.len() as u64;
        older.next_id = first.saturating_sub(1);
        let entries = taken
            .into_iter()
            .enumerate()
            .map(|(at, update)| Entry {
                id: first + at as u64,
                update,
            })
            .collect::<Vec<_>>();
        let more = !older.held.is_empty() || older.before.is_some();
        older.oldest = entries.first().map(|entry| entry.id).filter(|_| more);
        let mut page = Page {
            before: older.oldest,
            entries,
            parts,
            ..Page::default()
        };
        if self.form != Form::Messages {
            older.answer_replies(&mut page);
            if more {
                older.remember_answers(&page);
            } else {
                older.answers.clear();
            }
        }
        Ok(page)
    }
}

/// The key every token of this run of hided is made with: drawn at random
/// when first needed, kept in memory only and never written, so a token
/// says nothing outside this run.
fn token_key() -> &'static ring::hmac::Key {
    static KEY: OnceLock<ring::hmac::Key> = OnceLock::new();
    KEY.get_or_init(|| {
        ring::hmac::Key::generate(ring::hmac::HMAC_SHA256, &ring::rand::SystemRandom::new())
            .expect("the system's random source")
    })
}

/// A word of a tool call as the phone is sent it: a fixed-length HMAC of it,
/// equal for equal words in this run, so the phone counts each file once
/// and the lines an edit changed without reading either.
fn token(text: &str) -> String {
    let tag = ring::hmac::sign(token_key(), text.as_bytes());
    tag.as_ref()[..12]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Counts the tokens one call is sent, refusing the next past [`CALL_TOKENS`].
struct Budget(usize);

impl Budget {
    fn take(&mut self, count: usize) -> bool {
        if self.0 + count > CALL_TOKENS {
            return false;
        }
        self.0 += count;
        true
    }
}

/// The keys of a call's input the phone's rule reads, matched without case:
/// the command a shell call ran, and the words that name what a call worked
/// on, in the order `SUBJECT_KEYS` of `web/src/desk.ts` trusts them. Every
/// other key is a word the agent chose, such as a file's name, and is left
/// out with its value.
const INPUT_KEYS: [&str; 14] = [
    "command",
    "pattern",
    "query",
    "q",
    "regex",
    "glob",
    "url",
    "path",
    "file_path",
    "filepath",
    "searchpath",
    "directorypath",
    "searchdirectory",
    "directory",
];

/// A call's input as the phone is sent it: a word as a token, and of an
/// object only the keys [`INPUT_KEYS`] names, so the phone's rule finds the
/// word that names what the call worked on and no key the agent chose.
fn tokened_input(value: &Value, budget: &mut Budget) -> Option<Value> {
    match value {
        Value::Object(fields) => Some(Value::Object(
            fields
                .iter()
                .filter(|(key, _)| INPUT_KEYS.iter().any(|kept| key.eq_ignore_ascii_case(kept)))
                .filter_map(|(key, item)| {
                    tokened_words(item, 1, budget).map(|item| (key.clone(), item))
                })
                .collect(),
        )),
        _ => tokened_words(value, 1, budget),
    }
}

/// A value's words as tokens, an object's as a list without its keys.
fn tokened_words(value: &Value, depth: usize, budget: &mut Budget) -> Option<Value> {
    match value {
        Value::String(text) => budget.take(1).then(|| Value::String(token(text))),
        Value::Array(items) if depth < INPUT_DEPTH => Some(Value::Array(
            items
                .iter()
                .take(INPUT_ITEMS)
                .filter_map(|item| tokened_words(item, depth + 1, budget))
                .collect(),
        )),
        Value::Object(fields) if depth < INPUT_DEPTH => Some(Value::Array(
            fields
                .values()
                .take(INPUT_ITEMS)
                .filter_map(|item| tokened_words(item, depth + 1, budget))
                .collect(),
        )),
        _ => None,
    }
}

/// A side of a change as tokens, one per line, or `None` past the budget.
fn tokened_lines(text: &str, budget: &mut Budget) -> Option<String> {
    let lines = text.split('\n').collect::<Vec<_>>();
    budget.take(lines.len()).then(|| {
        lines
            .iter()
            .map(|line| token(line))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// An id as the phone is sent it: as written within [`ID_CHARS`], else its
/// token, so one id always reads the same.
fn wire_id(id: &str) -> String {
    if id.chars().count() <= ID_CHARS {
        id.to_owned()
    } else {
        token(id)
    }
}

/// What a question's answer is matched to it by, as the phone is sent it:
/// a token of the id its record gave it, or of its whole words, so two
/// questions whose shown words or ids read alike once cut stay apart.
fn question_key(id: Option<&str>, text: &str) -> String {
    match id {
        Some(id) => token(&format!("id\u{0}{id}")),
        None => token(&format!("text\u{0}{text}")),
    }
}

/// `text` within `limit` characters, `…` saying it was cut.
fn cut(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// The marks of a call the phone draws by, made anew from the fields it
/// reads alone: when it ran, the agent's own question (each question's
/// words, its choices' names and the key its answer is matched by), the
/// operator's answers, and the answers a later page named by the question's
/// id, words or place, each named by the same key. The phone is sent what
/// the agent says to the operator and what the operator answers, never what
/// a tool did (the Conductor's decision, `docs/ui-behavior/phone-app.md`).
/// A call that made a Hide part keeps its time alone.
fn call_meta(update: &Value, part: bool) -> Option<Value> {
    let hide = &update["_meta"]["hide"];
    let mut kept = Map::new();
    if let Some(at) = hide["at_ms"].as_u64() {
        kept.insert("at_ms".to_owned(), json!(at));
    }
    if part {
        return (!kept.is_empty()).then(|| json!({"hide": kept}));
    }
    // Where the agent compacted: a phone that knows the mark draws its line,
    // and one that does not draws nothing for an update of a call it never saw.
    if hide["compaction"] == true {
        kept.insert("compaction".to_owned(), json!(true));
    }
    // Where a turn was cut short, and why in the core's words: the phone
    // draws the same end line, and one that does not know the mark draws
    // nothing.
    if let Some(reason @ ("interrupted" | "error" | "limit")) = hide["turn_end"]["reason"].as_str()
    {
        kept.insert("turn_end".to_owned(), json!({"reason": reason}));
    }
    if let Some(questions) = hide["question"].as_array() {
        let questions = questions
            .iter()
            .take(QUESTIONS)
            .map(|question| {
                let choices = question["choices"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(QUESTIONS)
                    .map(|choice| json!(cut(choice.as_str().unwrap_or_default(), CHOICE_CHARS)))
                    .collect::<Vec<_>>();
                let text = question["text"].as_str().unwrap_or_default();
                json!({
                    "text": cut(text, QUESTION_CHARS), "choices": choices,
                    "id": question_key(question["id"].as_str(), text),
                })
            })
            .collect::<Vec<_>>();
        kept.insert("question".to_owned(), Value::Array(questions));
    }
    if let Some(answers) = hide["answers"].as_array() {
        let answers = answers
            .iter()
            .take(QUESTIONS)
            .map(|answer| {
                answer
                    .as_str()
                    .map_or(Value::Null, |text| json!(cut(text, ANSWER_CHARS)))
            })
            .collect::<Vec<_>>();
        kept.insert("answers".to_owned(), Value::Array(answers));
    }
    if let Some(answered) = hide["answered"].as_array() {
        let answered = answered
            .iter()
            .take(QUESTIONS)
            .filter_map(|one| {
                let answer = json!(cut(one["answer"].as_str()?, ANSWER_CHARS));
                if let Some(at) = one["index"].as_u64() {
                    return Some(json!({"index": at, "answer": answer}));
                }
                let key = match (one["id"].as_str(), one["text"].as_str()) {
                    (Some(id), _) => question_key(Some(id), ""),
                    (None, Some(text)) => question_key(None, text),
                    (None, None) => return None,
                };
                Some(json!({"id": key, "answer": answer}))
            })
            .collect::<Vec<_>>();
        kept.insert("answered".to_owned(), Value::Array(answered));
    }
    (!kept.is_empty()).then(|| json!({"hide": kept}))
}

/// A tool call or its update as the phone is sent it: its id, kind, state,
/// marks, and its input, places and changes as tokens; never its title, its
/// output or an image it made. A call that made a Hide part keeps no input,
/// since its part says what it did.
fn redact_call(update: &Value, part: bool) -> Value {
    let mut out = Map::new();
    for key in ["sessionUpdate", "kind", "status"] {
        if let Some(word) = update[key].as_str() {
            out.insert(key.to_owned(), json!(cut(word, NAME_CHARS)));
        }
    }
    if let Some(id) = update["toolCallId"].as_str() {
        out.insert("toolCallId".to_owned(), json!(wire_id(id)));
    }
    if update["sessionUpdate"] == "tool_call" {
        out.insert("title".to_owned(), json!(""));
    }
    if let Some(meta) = call_meta(update, part) {
        out.insert("_meta".to_owned(), meta);
    }
    if part {
        return Value::Object(out);
    }
    let mut budget = Budget(0);
    let mut cut = false;
    if let Some(input) = update.get("rawInput") {
        match tokened_input(input, &mut budget) {
            Some(input) => {
                out.insert("rawInput".to_owned(), input);
            }
            None if input.is_string() => cut = true,
            None => {}
        }
    }
    if let Some(locations) = update["locations"].as_array() {
        let places = locations
            .iter()
            .take(INPUT_ITEMS)
            .filter_map(|place| place["path"].as_str())
            .filter(|_| budget.take(1))
            .map(|path| json!({"path": token(path)}))
            .collect::<Vec<_>>();
        out.insert("locations".to_owned(), Value::Array(places));
    }
    if let Some(content) = update["content"].as_array() {
        let mut diffs = Vec::new();
        for diff in content.iter().filter(|item| item["type"] == "diff") {
            let Some(path) = diff["path"].as_str() else {
                continue;
            };
            let old = match diff["oldText"].as_str() {
                Some(text) => match tokened_lines(text, &mut budget) {
                    Some(lines) => Value::String(lines),
                    None => {
                        cut = true;
                        break;
                    }
                },
                None => Value::Null,
            };
            let Some(new) =
                tokened_lines(diff["newText"].as_str().unwrap_or_default(), &mut budget)
            else {
                cut = true;
                break;
            };
            diffs
                .push(json!({"type": "diff", "path": token(path), "oldText": old, "newText": new}));
        }
        // Past the budget the call says it changed its files and not by how
        // much: no change of it is sent rather than some.
        if cut {
            diffs.clear();
        }
        out.insert("content".to_owned(), Value::Array(diffs));
    }
    // Past its bytes as sent, the call leaves out its changes, then its
    // input and places, until its kind, state, time and question are left.
    let len =
        |out: &Map<String, Value>| serde_json::to_string(out).map_or(usize::MAX, |text| text.len());
    if len(&out) > CALL_BYTES {
        cut = true;
        if let Some(content) = out.get_mut("content") {
            *content = json!([]);
        }
    }
    if len(&out) > CALL_BYTES {
        out.remove("rawInput");
        out.remove("locations");
    }
    if cut {
        let meta = out.entry("_meta").or_insert_with(|| json!({"hide": {}}));
        meta["hide"]["truncated"] = json!(true);
    }
    Value::Object(out)
}

/// A message's piece as the phone is sent it: words as written, cut words
/// marked `…`, an image by its type alone, a file by its name alone.
fn redact_block(block: &Value) -> Option<Value> {
    let name = |field: &Value| field.as_str().map(|text| cut(text, NAME_CHARS));
    match block["type"].as_str()? {
        "text" => {
            let text = block["text"].as_str()?;
            let mut text = cut(text, MESSAGE_CHARS);
            if block["_meta"]["hide"]["truncated"] == true && !text.ends_with('…') {
                text.push('…');
            }
            Some(json!({"type": "text", "text": text}))
        }
        // A photo's or a file's type and name are cut as every name.
        "image" => Some(json!({"type": "image", "mimeType": name(&block["mimeType"]), "data": ""})),
        "resource_link" => Some(json!({
            "type": "resource_link", "name": name(&block["name"]), "uri": "",
            "mimeType": name(&block["mimeType"]),
        })),
        _ => None,
    }
}

/// The base64 bytes of a picture the operator's own message holds.
fn picture_data(update: &Value) -> Option<&str> {
    (update["sessionUpdate"] == "user_message_chunk"
        && update["_meta"]["hide"]["origin"].is_null()
        && update["content"]["type"] == "image")
        .then(|| update["content"]["data"].as_str())
        .flatten()
        .filter(|data| !data.is_empty())
}

/// What a phone asks for such a picture by ([`Transcript::picture`]): a
/// token of its bytes, which says nothing of where they are.
fn picture_name(update: &Value) -> Option<String> {
    picture_data(update).map(token)
}

/// The operator's stop as a thread bundle from before the end mark draws
/// it: the words Claude Code writes, marked `interrupted`, which it shows as
/// its own `중단됨`; a refusal, which it never drew, is sent nothing.
fn old_stop(update: &Value) -> Option<Value> {
    let hide = &update["_meta"]["hide"];
    if hide["turn_end"]["reason"] != "interrupted" {
        return None;
    }
    let mut marks = json!({"origin": "interrupted"});
    if let Some(at) = hide["at_ms"].as_u64() {
        marks["at_ms"] = json!(at);
    }
    Some(json!({
        "sessionUpdate": "user_message_chunk",
        "messageId": wire_id(update["toolCallId"].as_str()?),
        "content": {"type": "text", "text": "[Request interrupted by user]"},
        "_meta": {"hide": marks},
    }))
}

/// An update as a phone that reads the thread is sent it; `None` for one it
/// has no use for. A turn's end reaches a bundle that draws its line as its
/// mark, and an older one as the operator's stop it drew (`old_stop`).
/// Where background work ended reaches a bundle that draws it only when it
/// failed, as its kind and result: the phone shows the
/// agent's words and what the operator answers, never what a tool did, and a
/// failure is the one end the operator may act on (operator decision 12-01);
/// an end that does not say its kind, and where background work started,
/// reach no phone.
fn redact(update: &Value, parts: &BTreeMap<String, HideCall>, form: Form) -> Option<Value> {
    if !update["_meta"]["hide"]["background_start"].is_null() {
        return None;
    }
    if form != Form::ThreadTurnEnds && !update["_meta"]["hide"]["turn_end"].is_null() {
        return old_stop(update);
    }
    let end = &update["_meta"]["hide"]["background_end"];
    if !end.is_null() {
        if !form.draws_background_ends()
            || end["result"] != "failed"
            || update["sessionUpdate"] != "tool_call"
        {
            return None;
        }
        let mut hide = json!({"background_end": {
            "kind": cut(end["kind"].as_str()?, NAME_CHARS),
            "result": "failed",
        }});
        if let Some(at) = update["_meta"]["hide"]["at_ms"].as_u64() {
            hide["at_ms"] = json!(at);
        }
        return Some(json!({
            "sessionUpdate": "tool_call",
            "toolCallId": wire_id(update["toolCallId"].as_str()?),
            "title": "",
            "status": "failed",
            "_meta": {"hide": hide},
        }));
    }
    match update["sessionUpdate"].as_str()? {
        kind @ ("user_message_chunk" | "agent_message_chunk") => {
            let mut out =
                json!({"sessionUpdate": kind, "content": redact_block(&update["content"])?});
            if let Some(name) = picture_name(update) {
                out["content"]["_meta"] = json!({"hide": {"picture": name}});
            }
            if let Some(message) = update["messageId"].as_str() {
                out["messageId"] = json!(wire_id(message));
            }
            // Its marks, made anew from the fields the phone reads, each
            // word within its cap.
            let hide = &update["_meta"]["hide"];
            let mut kept = Map::new();
            for (key, limit) in [
                ("origin", NAME_CHARS),
                ("from", NAME_CHARS),
                ("kind", NAME_CHARS),
                ("summary", SUMMARY_CHARS),
            ] {
                if let Some(text) = hide[key].as_str() {
                    kept.insert(key.to_owned(), json!(cut(text, limit)));
                }
            }
            if let Some(at) = hide["at_ms"].as_u64() {
                kept.insert("at_ms".to_owned(), json!(at));
            }
            // Hide's own ring for a delegated session's end is that end, which
            // the phone draws on the rail as the desktop does: the session's
            // name, whether it stopped and the stop's reason word, nothing more.
            if let (Some(name), Some(stopped)) = (
                hide["notice"]["name"].as_str(),
                hide["notice"]["stopped"].as_bool(),
            ) {
                let reason = hide["notice"]["reason"]
                    .as_str()
                    .map(|reason| cut(reason, NAME_CHARS));
                kept.insert(
                    "notice".to_owned(),
                    json!({"name": cut(name, NAME_CHARS), "stopped": stopped, "reason": reason}),
                );
            }
            if !kept.is_empty() {
                out["_meta"] = json!({"hide": kept});
            }
            Some(out)
        }
        // A thought is counted in its run, never read on the phone.
        "agent_thought_chunk" => Some(json!({
            "sessionUpdate": "agent_thought_chunk",
            "messageId": update["messageId"].as_str().map(wire_id),
            "content": {"type": "text", "text": ""},
        })),
        "tool_call" | "tool_call_update" => {
            let id = update["toolCallId"].as_str()?;
            Some(redact_call(update, parts.contains_key(id)))
        }
        "plan" => Some(json!({"sessionUpdate": "plan", "entries": []})),
        _ => None,
    }
}

/// A Hide part as the phone is sent it: a View by a token of its target,
/// since the phone lists Views on its own tab.
fn redact_part(part: &HideCall) -> Value {
    let mut value = serde_json::to_value(part).unwrap_or(Value::Null);
    if let HideCall::View { target, .. } = part {
        value["target"] = json!(token(target));
    }
    // A letter's body and a spawn's intent are cut as a message is, and a
    // name as every name, so one part stays within an item.
    if let Value::Object(fields) = &mut value {
        for (key, field) in fields.iter_mut() {
            if let Value::String(text) = field {
                let limit = if matches!(key.as_str(), "body" | "intent") {
                    MESSAGE_CHARS
                } else {
                    NAME_CHARS
                };
                *text = cut(text, limit);
            }
        }
    }
    value
}

/// The room a reply's addressee may still take: a reply sent with no `to`
/// is addressed by the core after the page is measured (`Core::thread_sessions`),
/// with a name of at most [`NAME_CHARS`] and its place among the frame's
/// sessions past the [`SESSIONS`] the frame keeps room for, so the page is
/// measured as it may leave, its largest form.
fn unaddressed_room(part: &Value) -> usize {
    if part["kind"] == "letter" && part["to"].is_null() && part["reply_to"].is_string() {
        REPLY_ADDRESSEE_BYTES
    } else {
        0
    }
}

/// Keep each placement within the space reserved for it, including its
/// key and a bot's display name. An oversized pane or device is omitted
/// instead of turning a shortened id into a destination.
pub(super) fn wire_sessions(sessions: BTreeMap<String, hide_core::ThreadSession>) -> Value {
    let places = sessions.into_iter().filter_map(|(id, mut place)| {
        if let Some(name) = place.name.as_mut() {
            *name = cut(name, NAME_CHARS);
        }
        let wire = json!(place);
        (json!({&id: &wire}).to_string().len() <= SESSION_BYTES).then_some((id, wire))
    });
    Value::Object(places.collect())
}

/// The names `parts` and the updates' letters name, for placing.
pub fn named_sessions(page: &Page) -> (Vec<Value>, BTreeMap<String, HideCall>) {
    let updates = page.entries.iter().map(|entry| &entry.update);
    // A name past what the phone is sent of it names no session it holds.
    let short = |name: Option<&str>| name.is_some_and(|name| name.chars().count() <= NAME_CHARS);
    // A reply that names no one yet is one the core may address from the
    // letter it sent (`Core::thread_sessions`); it is no name to place, so it
    // takes none of the [`SESSIONS`] places, and the page bounds how many.
    let unaddressed = |part: &HideCall| {
        matches!(
            part,
            HideCall::Letter {
                to: None,
                reply_to: Some(_),
                intent: Some(_),
                ..
            }
        )
    };
    let mut parts: BTreeMap<String, HideCall> = page
        .parts
        .iter()
        .filter(|(_, part)| match part {
            HideCall::Letter { .. } if unaddressed(part) => false,
            HideCall::Letter { to, .. } => short(to.as_deref()),
            HideCall::Spawn { name, .. } => short(name.as_deref()),
            _ => false,
        })
        .take(SESSIONS)
        .map(|(id, part)| (id.clone(), part.clone()))
        .collect();

    let mut ledger_updates: Vec<Value> = updates
        .clone()
        .filter(|update| short(update["_meta"]["hide"]["from"].as_str()))
        .take(SESSIONS.saturating_sub(parts.len()))
        .map(|update| {
            let hide = &update["_meta"]["hide"];
            json!({"_meta": {"hide": {"from": hide["from"], "summary": hide["summary"]}}})
        })
        .collect();
    ledger_updates.extend(updates.chain(&page.reply_completions).filter_map(|update| {
        let id = update["toolCallId"].as_str()?;
        let part = page.parts.get(id)?;
        if !unaddressed(part)
            || update["sessionUpdate"] != "tool_call_update"
            || update["status"] != "completed"
        {
            return None;
        }
        parts.insert(id.to_owned(), part.clone());
        Some(json!({
            "sessionUpdate": "tool_call_update",
            "status": "completed",
            "toolCallId": id,
            "_meta": {"hide": {"at_ms": update["_meta"]["hide"]["at_ms"]}}
        }))
    }));
    (ledger_updates, parts)
}

/// The frame's fields for `page` in `form`: `messages` for an older phone,
/// and for one that reads the thread its `updates` (each `{id, update}`),
/// the `parts` of their calls and where the `sessions` they name run.
pub fn fields(page: &Page, form: Form, sessions: Value) -> Map<String, Value> {
    let mut fields = Map::new();
    match form {
        Form::Messages => {
            fields.insert("messages".to_owned(), json!(messages(&page.entries)));
        }
        Form::Thread | Form::ThreadEnds | Form::ThreadTurnEnds => {
            // Each update with the part it carries, as `sent_len` counted
            // them: a part goes with the call that made it.
            let mut parts = Map::new();
            let updates = page
                .entries
                .iter()
                .filter_map(|entry| {
                    let sent = Sent::of(&entry.update, &page.parts, form)?;
                    parts.extend(sent.part);
                    Some(json!({"id": entry.id, "update": sent.update}))
                })
                .collect::<Vec<_>>();
            fields.insert("updates".to_owned(), Value::Array(updates));
            if let Some(id) = page.drop_from {
                fields.insert("drop_from".to_owned(), json!(id));
            }
            fields.insert("parts".to_owned(), Value::Object(parts));
            fields.insert("sessions".to_owned(), sessions);
        }
    }
    fields
}

/// One message as an older phone draws it.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
pub struct Message {
    /// The id of its first update: unique and in order.
    pub id: u64,
    /// `you`, `agent`, or `stopped` for an interruption.
    pub who: &'static str,
    pub text: String,
    pub truncated: bool,
    pub at_ms: u64,
    /// The images the operator's message carries, never their bytes; absent
    /// at none. A phone finds its own reply's photos by it.
    #[serde(skip_serializing_if = "is_zero")]
    pub images: u32,
    /// The names of the files the operator's message names by their paths;
    /// absent at none. A phone finds its own reply by the upload id in such
    /// a name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

/// The operator's and the agent's words as an older phone draws them: the
/// chunks of one message joined, an interruption as `stopped`, a letter as
/// the operator's words as that phone always drew it, and every call and
/// thought left out.
pub fn messages(entries: &[Entry]) -> Vec<Message> {
    let mut messages: Vec<(MessageKey, Message)> = Vec::new();
    for entry in entries {
        // The operator's stop, which the thread marks as the turn's end, is
        // the `stopped` message such a phone always drew.
        let hide = &entry.update["_meta"]["hide"];
        if hide["turn_end"]["reason"] == "interrupted" {
            let key = MessageKey {
                kind: "turn_end".to_owned(),
                message: None,
                origin: Some("interrupted".to_owned()),
            };
            let message = Message {
                id: entry.id,
                who: "stopped",
                // The words such a phone was sent for it, which it draws as its own `중단됨`.
                text: "[Request interrupted by user]".to_owned(),
                truncated: false,
                at_ms: hide["at_ms"].as_u64().unwrap_or(0),
                images: 0,
                files: Vec::new(),
            };
            messages.push((key, message));
            continue;
        }
        let Some(key) = message_key(&entry.update) else {
            continue;
        };
        let block = &entry.update["content"];
        let text = block["text"].as_str().unwrap_or_default();
        let truncated = block["_meta"]["hide"]["truncated"] == true;
        let (images, file) = match block["type"].as_str() {
            Some("image") => (1, None),
            Some("resource_link") => (0, block["name"].as_str().map(|name| cut(name, NAME_CHARS))),
            _ => (0, None),
        };
        let who = if key.kind == "agent_message_chunk" {
            "agent"
        } else {
            "you"
        };
        match messages.last_mut() {
            Some((last, message)) if *last == key && key.message.is_some() => {
                if !message.truncated {
                    message.text.push_str(text);
                    if let Some((cut, _)) = message.text.char_indices().nth(MESSAGE_CHARS) {
                        message.text.truncate(cut);
                        message.truncated = true;
                    }
                }
                message.truncated |= truncated;
                message.images += images;
                message.files.extend(file);
            }
            _ => messages.push((
                key,
                Message {
                    id: entry.id,
                    who,
                    text: text.to_owned(),
                    truncated,
                    at_ms: entry.update["_meta"]["hide"]["at_ms"].as_u64().unwrap_or(0),
                    images,
                    files: file.into_iter().collect(),
                },
            )),
        }
    }
    messages
        .into_iter()
        .map(|(_, mut message)| {
            message.text = message.text.trim().to_owned();
            if message.who != "you" {
                message.images = 0;
                message.files.clear();
            }
            message
        })
        .filter(|message| {
            !message.text.is_empty() || message.images > 0 || !message.files.is_empty()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::path::PathBuf;

    thread_local! {
        /// How often this test's reader read the record.
        pub(super) static READS: Cell<usize> = const { Cell::new(0) };
    }

    const ID: &str = "b92ea92e-9a98-4f83-b0cd-566cf1cdc37a";
    /// The thread sample's checkout, replaced by the real folder.
    const CHECKOUT: &str = "/work/app";

    /// A session in a home of its own, read by its path: Claude Code's
    /// unless [`Session::real`] places another agent's.
    struct Session {
        _home: tempfile::TempDir,
        agent: Agent,
        /// The id the engine names the session by, for an agent whose
        /// session is a row of a database rather than a file.
        id: Option<String>,
        home: PathBuf,
        cwd: PathBuf,
        path: PathBuf,
    }

    /// A real session's file at `to`, its checkout replaced by `cwd`.
    fn install(fixture: &std::path::Path, to: &std::path::Path, cwd: &std::path::Path) {
        let text = std::fs::read_to_string(fixture).unwrap();
        let native = serde_json::to_string(cwd.to_str().unwrap()).unwrap();
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, text.replace(CHECKOUT, &native[1..native.len() - 1])).unwrap();
    }

    impl Session {
        fn new(lines: &[String]) -> Self {
            let home = tempfile::tempdir().unwrap();
            let root = hide_platform::fs::identity::canonical(home.path()).unwrap();
            let cwd = root.join("app");
            std::fs::create_dir(&cwd).unwrap();
            let path = root.join(format!(".claude/projects/-work-app/{ID}.jsonl"));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let session = Self {
                _home: home,
                agent: Agent::Claude,
                id: None,
                home: root,
                cwd,
                path,
            };
            std::fs::write(&session.path, "").unwrap();
            session.append(lines);
            session
        }

        /// The real session of `agent` the thread reader's contract reads
        /// (`hide-session/tests/it/thread.rs`), where that agent writes it.
        fn real(agent: Agent) -> Self {
            let session = Self::new(&[]);
            let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../hide-session/tests/fixtures/thread");
            let (fixture, path) = match agent {
                Agent::Claude => (
                    fixtures.join(format!("claude-2.1.314/projects/-work-app/{ID}.jsonl")),
                    session.path.clone(),
                ),
                Agent::Codex => {
                    let name =
                        "rollout-2026-10-30T12-07-30-01a18cb5-3c3a-7060-b86b-164ca517dc11.jsonl";
                    (
                        fixtures
                            .join("codex-0.166.0/sessions/2026/10/30")
                            .join(name),
                        session.home.join(".codex/sessions/2026/10/30").join(name),
                    )
                }
                Agent::Pi => {
                    let encoded = session
                        .cwd
                        .to_str()
                        .unwrap()
                        .trim_start_matches(['/', '\\'])
                        .replace(['/', '\\', ':'], "-");
                    (
                        fixtures.join("pi-1.0.4/session.jsonl"),
                        session
                            .home
                            .join(".pi/agent/sessions")
                            .join(format!("--{encoded}--"))
                            .join("2026-10-30T12-06-36-445Z_01a18cb4-6a9d-759a-94ee-7216aba6e3c6.jsonl"),
                    )
                }
                Agent::Omp => {
                    let temp =
                        hide_platform::fs::identity::canonical(std::env::temp_dir()).unwrap();
                    let relative = session
                        .cwd
                        .strip_prefix(temp)
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .to_owned();
                    let bucket = format!("-tmp-{}", relative.replace(['/', '\\', ':'], "-"));
                    (
                        fixtures.join("omp-18.7.0/session.jsonl"),
                        session.home.join(".omp/agent/sessions").join(bucket).join(
                            "2026-10-30T12-38-33-148Z_01a18cd1-a9bc-75c4-9fc0-613bba53d364.jsonl",
                        ),
                    )
                }
                Agent::Grok => {
                    let group = session
                        .cwd
                        .to_str()
                        .unwrap()
                        .bytes()
                        .map(|byte| {
                            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                                (byte as char).to_string()
                            } else {
                                format!("%{byte:02X}")
                            }
                        })
                        .collect::<String>();
                    let folder = session
                        .home
                        .join(".grok/sessions")
                        .join(group)
                        .join("01a18cbf-c706-7260-9188-d8a0c2fd7c59");
                    install(
                        &fixtures.join("grok-1.0.70/summary.json"),
                        &folder.join("summary.json"),
                        &session.cwd,
                    );
                    (
                        fixtures.join("grok-1.0.70/updates.jsonl"),
                        folder.join("updates.jsonl"),
                    )
                }
                Agent::Antigravity => {
                    let id = "c776c564-b0a3-4856-a0cf-85b005a64314";
                    let sessions = session.home.join(".gemini/antigravity-cli/brain");
                    let transcript = hide_session::antigravity::transcript(&sessions, id);
                    install(
                        &fixtures.join("antigravity-1.4.11/transcript_full.jsonl"),
                        &transcript,
                        &session.cwd,
                    );
                    // agy's index row is what proves the conversation's checkout.
                    let folder = session.home.join(".gemini/antigravity-cli");
                    std::fs::create_dir_all(folder.join("conversations")).unwrap();
                    std::fs::write(folder.join("conversations").join(format!("{id}.db")), b"")
                        .unwrap();
                    let index =
                        rusqlite::Connection::open(folder.join("conversation_summaries.db"))
                            .unwrap();
                    index
                        .execute_batch(
                            &std::fs::read_to_string(
                                fixtures.join("../adapters/antigravity-1.3.6/summaries.sql"),
                            )
                            .unwrap(),
                        )
                        .unwrap();
                    let wire = hide_platform::path::to_wire(&session.cwd).unwrap();
                    let slash = if wire.starts_with('/') { "" } else { "/" };
                    let uri = format!("file://{slash}{}", wire.replace(' ', "%20"));
                    index
                        .execute(
                            "INSERT INTO conversation_summaries (conversation_id, title, last_modified_time, \
                             workspace_uris, parent_conversation_id, last_user_input_time, app_data_dir) \
                             VALUES (?1, 'login card', ?3, ?2, '', ?3, 'antigravity-cli')",
                            rusqlite::params![id, json!([uri]).to_string(), "2026-10-30 12:22:45+00:00"],
                        )
                        .unwrap();
                    return Self {
                        agent,
                        id: Some(id.to_owned()),
                        path: transcript,
                        ..session
                    };
                }
                other => panic!("no real session of {other:?} here"),
            };
            install(&fixture, &path, &session.cwd);
            Self {
                agent,
                path,
                ..session
            }
        }

        fn append(&self, lines: &[String]) {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(&self.path)
                .unwrap();
            for line in lines {
                writeln!(file, "{line}").unwrap();
            }
        }

        fn source(&self) -> Source {
            Source {
                agent: self.agent,
                identity: match &self.id {
                    Some(id) => SessionIdentity::id(id.clone()),
                    None => SessionIdentity::path(self.path.clone()),
                },
                cwd: Some(self.cwd.to_str().unwrap().to_owned()),
                continued_in: None,
            }
        }

        fn open(&self, form: Form) -> (Transcript, Page) {
            Transcript::open(
                &Accounts::new(&self.home),
                &AccountKey::Default,
                self.source(),
                form,
            )
            .unwrap()
        }

        fn record(&self, role: &str, content: Value, second: u32) -> String {
            json!({
                "type": role, "isSidechain": false, "uuid": format!("{role}-{second}-{}", content.to_string().len()),
                "timestamp": format!("2026-10-30T12:{:02}:{:02}Z", second / 60, second % 60),
                "cwd": self.cwd, "sessionId": ID,
                "message": {"role": role, "id": format!("msg_{second}"), "content": content},
            })
            .to_string()
        }

        fn human(&self, text: &str, second: u32) -> String {
            self.record("user", json!(text), second)
        }

        fn assistant(&self, text: &str, second: u32) -> String {
            self.record("assistant", json!([{"type": "text", "text": text}]), second)
        }
    }

    /// An answer its agent still writes into is read at every look. One that
    /// stands as the phone has it, a question that waits, brings nothing and
    /// not the whole page again; one that changed brings the change, or the
    /// newest page to a phone that cannot drop what it holds.
    #[test]
    fn a_message_still_being_written_is_sent_again_only_when_it_changed() {
        const ASKING: &str = "ses_d4578a6f1ffep5LanZrQFv10Ip";
        for form in [Form::ThreadTurnEnds, Form::Messages] {
            let session = Session::new(&[]);
            let database = hide_agent_adapter::SessionFormat::OpenCode
                .adapter()
                .place_in(&session.home, hide_agent_adapter::AccountPath::Sessions);
            std::fs::create_dir_all(database.parent().unwrap()).unwrap();
            let sql = std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../hide-session/tests/fixtures/adapters/opencode-2.6.7/asking.sql"),
            )
            .unwrap();
            let server = rusqlite::Connection::open(&database).unwrap();
            let cwd = hide_platform::path::to_wire(&session.cwd).unwrap();
            server.execute_batch(&sql.replace(CHECKOUT, &cwd)).unwrap();
            let session = Session {
                agent: Agent::OpenCode,
                id: Some(ASKING.to_owned()),
                ..session
            };
            let (mut open, page) = session.open(form);
            let asked = |entry: &Entry| entry.update["toolCallId"] == "call_04070";
            assert!(page.entries.iter().any(asked), "the open question");
            for _ in 0..3 {
                READS.set(0);
                assert_eq!(open.poll().unwrap(), Tail::Entries(Page::default()));
                assert_eq!(READS.get(), 1);
            }
            server
                .execute_batch(
                    "UPDATE session_part SET data = \
                     json_set(data, '$.state.input.questions[0].question', '무슨 색?')",
                )
                .unwrap();
            let changed = open.poll().unwrap();
            if form == Form::Messages {
                assert_eq!(changed, Tail::Reset);
                continue;
            }
            let Tail::Entries(sent) = changed else {
                panic!("read anew")
            };
            assert!(sent.drop_from.is_some());
            assert!(
                json!(sent.entries[0].update)
                    .to_string()
                    .contains("무슨 색?")
            );
            READS.set(0);
            assert_eq!(open.poll().unwrap(), Tail::Entries(Page::default()));
            assert_eq!(READS.get(), 1);
        }
    }

    /// The words of a page's messages, oldest first.
    fn words(page: &Page) -> Vec<String> {
        messages(&page.entries)
            .into_iter()
            .map(|message| message.text)
            .collect()
    }

    fn texts(prefix: &str, range: std::ops::Range<u32>) -> Vec<String> {
        range.map(|index| format!("{prefix}{index}")).collect()
    }

    /// Where a phone's words were said after: the agent's own last words,
    /// the same from an open page as from the record read anew, moved by
    /// more of them and by another session, never by the operator's.
    #[test]
    fn a_conversation_stands_where_its_agent_last_spoke() {
        let session = Session::new(&[]);
        session.append(&[session.human("m0", 0)]);
        let read = |session: &Session| {
            Transcript::said_last(
                &Accounts::new(&session.home),
                &AccountKey::Default,
                &session.source(),
            )
            .unwrap()
        };
        let (mut open, _) = session.open(Form::Thread);
        let unsaid = open.said();
        assert!(unsaid.is_some(), "it said nothing yet, which is known");
        assert_eq!(read(&session), unsaid);
        session.append(&[session.assistant("which one?", 1)]);
        assert_ne!(read(&session), unsaid);
        open.poll().unwrap();
        let asked = open.said();
        assert_eq!(read(&session), asked);
        session.append(&[session.human("the first", 2)]);
        open.poll().unwrap();
        assert_eq!(
            (open.said(), read(&session)),
            (asked.clone(), asked.clone())
        );
        session.append(&[session.assistant("shall I delete it?", 3)]);
        assert_ne!(read(&session), asked, "said while no page is open");
        open.poll().unwrap();
        assert_eq!(open.said(), read(&session));
    }

    #[test]
    fn a_page_holds_the_newest_messages_and_older_pages_walk_back_to_the_start() {
        let session = Session::new(&[]);
        let lines = (0..70)
            .map(|index| session.assistant(&format!("m{index}"), index))
            .collect::<Vec<_>>();
        session.append(&lines);
        let (open, newest) = session.open(Form::Thread);
        assert_eq!(words(&newest), texts("m", 40..70));
        let pager = open.pager();
        let older = pager.before(newest.before.unwrap()).unwrap();
        assert_eq!(words(&older), texts("m", 10..40));
        assert!(older.entries.last().unwrap().id < newest.entries[0].id);
        // A pull for a page already read, or for another conversation's,
        // is refused rather than answered with the wrong page.
        assert_eq!(
            pager.before(newest.before.unwrap()),
            Err(ReadError::Refused("conversation_cursor_stale".to_owned()))
        );
        let oldest = pager.before(older.before.unwrap()).unwrap();
        assert_eq!(words(&oldest), texts("m", 0..10));
        assert_eq!(oldest.before, None);
    }

    /// A find reads the whole record, newest hit first, and a hit off the
    /// pages the phone holds opens the conversation around it: a page with
    /// the words found on it, some of what came after, and pulls of what
    /// came before, which follows nothing the agent writes meanwhile.
    #[test]
    fn a_found_message_opens_the_conversation_around_it_and_older_pages_go_on_from_there() {
        let session = Session::new(&[]);
        let filler = "x".repeat(4 * 1024);
        let said = |at: u32| match at {
            40 | 1200 => format!("m{at} the Needle {filler}"),
            _ => format!("m{at} {filler}"),
        };
        session.append(
            &(0..1300)
                .map(|at| session.assistant(&said(at), at))
                .collect::<Vec<_>>(),
        );
        let accounts = Accounts::new(&session.home);
        let found = Transcript::find(
            &accounts,
            &AccountKey::Default,
            &session.source(),
            "needle",
            &std::sync::atomic::AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!((found.hits.len(), found.unavailable), (2, None));
        let (mut open, page, id) = Transcript::open_at(
            &accounts,
            &AccountKey::Default,
            session.source(),
            Form::ThreadTurnEnds,
            &found.hits[1],
        )
        .unwrap();
        let name = |text: &str| text.split(' ').next().unwrap().to_owned();
        let names = |page: &Page| {
            words(page)
                .iter()
                .map(|text| name(text))
                .collect::<Vec<_>>()
        };
        let hit = page.entries.iter().find(|entry| entry.id == id).unwrap();
        assert_eq!(name(hit.update["content"]["text"].as_str().unwrap()), "m40");
        let shown = names(&page);
        assert_eq!(shown.last().unwrap(), &format!("m{}", 40 + AFTER_HIT));
        assert!(entries_len(&page.entries, &page.parts) <= FRAME_BYTES);
        let older = open.pager().before(page.before.unwrap()).unwrap();
        let first: u32 = shown[0][1..].parse().unwrap();
        assert_eq!(names(&older).last().unwrap(), &format!("m{}", first - 1));
        session.append(&[session.assistant("m1300", 1300)]);
        assert_eq!(open.poll().unwrap(), Tail::Entries(Page::default()));
    }

    /// A picture pasted into the agent's own input is in its record alone:
    /// the phone is sent a name for it, none of its bytes, and reads it back
    /// by that name wherever in the record it is. One in a letter's words,
    /// which are no message of the operator's, has none.
    #[test]
    fn a_pasted_picture_is_named_to_the_phone_and_read_back_by_that_name() {
        let session = Session::new(&[]);
        let png = [0x89, b'P', b'N', b'G', 1, 2, 3];
        let pasted = json!([
            {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": STANDARD.encode(png)}},
            {"type": "text", "text": "이 화면 봐 줘"},
        ]);
        session.append(&[session.record("user", pasted, 1)]);
        // Enough after it that it is no longer on the newest page.
        let filler = "x".repeat(16 * 1024);
        session.append(
            &(2..300)
                .map(|at| session.assistant(&filler, at))
                .collect::<Vec<_>>(),
        );
        let (open, newest) = session.open(Form::ThreadTurnEnds);
        let pager = open.pager();
        let mut page = newest;
        while let Some(before) = page.before {
            page = pager.before(before).unwrap();
        }
        let sent = page
            .entries
            .iter()
            .filter_map(|entry| redact(&entry.update, &page.parts, Form::ThreadTurnEnds))
            .find(|update| update["content"]["type"] == "image")
            .unwrap();
        assert_eq!(sent["content"]["data"], "");
        let name = sent["content"]["_meta"]["hide"]["picture"]
            .as_str()
            .unwrap();
        let read = |name: &str| {
            Transcript::picture(
                &Accounts::new(&session.home),
                &AccountKey::Default,
                &session.source(),
                name,
            )
            .unwrap()
        };
        assert_eq!(read(name).as_deref(), Some(&png[..]));
        assert_eq!(read("0123456789abcdef01234567"), None);
        let mut letter = sent.clone();
        letter["content"]["data"] = json!("aGk=");
        letter["_meta"]["hide"]["origin"] = json!("letter");
        assert_eq!(picture_name(&letter), None);
    }

    #[test]
    fn appended_records_reach_the_phone_once_past_a_record_over_the_page() {
        let session = Session::new(&[]);
        session.append(&[session.human("테스트 다시 돌려줘", 1)]);
        let (mut open, page) = session.open(Form::Thread);
        assert_eq!(words(&page), ["테스트 다시 돌려줘"]);
        assert_eq!(open.poll().unwrap(), Tail::Entries(Page::default()));
        let huge = session.record(
            "user",
            json!([{"type": "tool_result", "tool_use_id": "t", "content": "x".repeat(5 * 1024 * 1024)}]),
            2,
        );
        session.append(&[huge, session.assistant("다 통과했어요", 3)]);
        let Tail::Entries(appended) = open.poll().unwrap() else {
            panic!("an append reads on");
        };
        assert_eq!(words(&appended), ["다 통과했어요"]);
        assert!(appended.entries[0].id > page.entries.last().unwrap().id);
        assert_eq!(open.poll().unwrap(), Tail::Entries(Page::default()));
    }

    /// Replies the core may still address take none of the places the
    /// page's names are kept to, and each is measured at the most its
    /// addressee may take once addressed, so the frame's bounds hold for the
    /// page as it leaves (review round 1).
    #[test]
    fn replies_to_address_are_outside_the_names_cap_and_measured_addressed() {
        let reply = |to: Option<String>| HideCall::Letter {
            to,
            body: Some("OK".to_owned()),
            letter_kind: Some("reply".to_owned()),
            reply_to: Some("letter-7".to_owned()),
            intent: Some("ok".to_owned()),
        };
        let mut parts = BTreeMap::new();
        let mut entries = Vec::new();
        for index in 0..(SESSIONS + 1) {
            let (named, unnamed) = (format!("n{index:03}"), format!("r{index:03}"));
            parts.insert(named.clone(), reply(Some(format!("agent-{index}"))));
            parts.insert(unnamed.clone(), reply(None));
            for (id, update) in [(named, "tool_call"), (unnamed, "tool_call_update")] {
                entries.push(Entry::new(
                    entries.len() as u64,
                    json!({"sessionUpdate": update, "toolCallId": id, "kind": "execute", "status": "completed"}),
                ));
            }
        }
        let page = Page {
            entries,
            parts,
            ..Page::default()
        };
        let (_, asked) = named_sessions(&page);
        let unaddressed = asked
            .values()
            .filter(|part| matches!(part, HideCall::Letter { to: None, .. }))
            .count();
        assert_eq!(unaddressed, SESSIONS + 1);
        assert_eq!(asked.len() - unaddressed, SESSIONS);
        let received = json!({"from": "A sender's cut name", "summary": "First line of a letter"});
        let placement = Page {
            entries: vec![Entry::new(0, json!({"_meta": {"hide": received}}))],
            ..Page::default()
        };
        assert_eq!(named_sessions(&placement).0[0]["_meta"]["hide"], received);
        // Measured before the core addresses it, a reply is no smaller than
        // after, with the widest name the phone is sent.
        let update = json!({"sessionUpdate": "tool_call", "toolCallId": "r", "kind": "execute", "status": "completed"});
        let before = sent_len(&update, &BTreeMap::from([("r".to_owned(), reply(None))]));
        let after = sent_len(
            &update,
            &BTreeMap::from([("r".to_owned(), reply(Some("\u{1}".repeat(4 * NAME_CHARS))))]),
        );
        assert!(
            before >= after + SESSION_BYTES,
            "{before} < {after} + {SESSION_BYTES}"
        );

        // The page of 65 replies fits on its own, including room for 65
        // placements. Actually send that page with each name addressed.
        let mut replies = Page {
            entries: page
                .entries
                .into_iter()
                .filter(|entry| entry.update["sessionUpdate"] == "tool_call_update")
                .collect(),
            parts: asked
                .into_iter()
                .filter(|(_, part)| matches!(part, HideCall::Letter { to: None, .. }))
                .collect(),
            ..Page::default()
        };
        let measured = entries_len(&replies.entries, &replies.parts);
        assert!(measured <= FRAME_BYTES);
        let mut places = BTreeMap::new();
        for (id, part) in &mut replies.parts {
            let HideCall::Letter { to, .. } = part else {
                unreachable!()
            };
            let addressee = format!("agent-{id}");
            *to = Some(addressee.clone());
            places.insert(
                addressee,
                hide_core::ThreadSession {
                    machine: "mac".into(),
                    name: Some("\u{1}".repeat(NAME_CHARS)),
                    ..Default::default()
                },
            );
        }
        let frame = fields(&replies, Form::Thread, wire_sessions(places));
        assert_eq!(frame["parts"].as_object().unwrap().len(), SESSIONS + 1);
        assert_eq!(frame["sessions"].as_object().unwrap().len(), SESSIONS + 1);
        assert!(
            serde_json::to_vec(&frame["updates"]).unwrap().len()
                + serde_json::to_vec(&frame["parts"]).unwrap().len()
                <= FRAME_BYTES
        );
        assert!(serde_json::to_vec(&frame).unwrap().len() + FRAME_REST_BYTES <= FRAME_LIMIT);
    }

    /// A reply's call on the phone, its cut answer read a poll later: the
    /// answer's update carries the reply again, under the call's id, so the
    /// core can address it there and the phone's letter line takes the name.
    /// In both cases the reader confirms the recorded session's owner.
    #[test]
    fn a_reply_answered_a_poll_after_its_call_is_carried_with_its_answer() {
        reply_answered_on_later_poll(false);
        reply_answered_on_later_poll(true);
    }

    fn reply_answered_on_later_poll(crosses_page: bool) {
        let session = Session::new(&[]);
        let call = reply_call(&session);
        let call = if crosses_page {
            session.append(&[session.human("Please reply.", 0)]);
            // Claude's raw page can be full between the call and its result,
            // even though the phone sent only a small part for the call.
            let mut record: Value = serde_json::from_str(&call).unwrap();
            record["padding"] = json!("x".repeat(hide_session::thread::THREAD_TAIL_BYTES as usize));
            record.to_string()
        } else {
            call
        };
        session.append(&[call]);
        let (mut open, first) = session.open(Form::Thread);
        assert_unsent_address(&first);
        append_reply_result(&session);
        let raw = open
            .reader
            .read(ThreadRead::From(open.live.start.clone()))
            .unwrap();
        assert_eq!(raw.more, crosses_page);
        assert_updated_address(&mut open);
    }

    #[test]
    fn a_reply_the_phone_read_in_older_history_is_updated_by_a_live_result() {
        for fetch_older in [false, true] {
            let session = Session::new(&[]);
            session.append(&[session.human("Please reply.", 0), reply_call(&session)]);
            let call_end = std::fs::metadata(&session.path).unwrap().len();
            // An oversized snapshot separates the source pages but takes
            // no room on screen. The live cursor begins in the small page
            // of conversation after it.
            let padding = json!({
                "type": "file-history-snapshot",
                "padding": "x".repeat(hide_session::thread::THREAD_PAGE_BYTES as usize),
            })
            .to_string();
            session.append(&[padding]);
            let visible = if fetch_older { PAGE_MESSAGES + 1 } else { 1 };
            for index in 0..visible {
                session.append(&[session.human("Another update.", 2 + index as u32)]);
            }
            let (mut open, first) = session.open(Form::Thread);
            assert!(open.live.start.position() >= call_end);
            if fetch_older {
                assert!(!first.parts.contains_key("r1"));
                let older = open.pager().before(first.before.unwrap()).unwrap();
                assert_unsent_address(&older);
                open.remember_replies(&older);
            } else {
                assert_unsent_address(&first);
            }
            append_reply_result(&session);
            assert_updated_address(&mut open);
        }
    }

    #[test]
    fn the_phone_names_a_completed_reply_the_first_time_it_scrolls_to_the_call() {
        let cut = r#"{"ok":true,"value":{"#;
        let full = r#"{"ok":true,"value":{"to":"agent-5"}}"#;
        let refused = r#"{"ok":false,"error":{"#;
        for (output, recovered) in [(cut, true), (full, false), (refused, false)] {
            let session = Session::new(&[]);
            session.append(&[session.human("Please reply.", 0), reply_call(&session)]);
            let padding = json!({
                "type": "file-history-snapshot",
                "padding": "x".repeat(hide_session::thread::THREAD_PAGE_BYTES as usize),
            })
            .to_string();
            session.append(&[padding]);
            for index in 0..=PAGE_MESSAGES {
                session.append(&[session.human("Another update.", 2 + index as u32)]);
            }
            session.append(&[session.record(
                "user",
                json!([{"type": "tool_result", "tool_use_id": "r1", "content": output}]),
                120,
            )]);
            let (open, first) = session.open(Form::Thread);
            let result = first
                .entries
                .iter()
                .find(|entry| entry.update["toolCallId"] == "r1")
                .unwrap();
            assert_eq!(result.update["sessionUpdate"], "tool_call_update");
            assert!(!first.parts.contains_key("r1"));
            let mut older = open.pager().before(first.before.unwrap()).unwrap();
            let (evidence, asked) = named_sessions(&older);
            assert_eq!(evidence.len(), usize::from(recovered));
            if recovered {
                assert_eq!(evidence[0]["toolCallId"], "r1");
                assert_eq!(
                    evidence[0]["_meta"]["hide"]["at_ms"],
                    result.update["_meta"]["hide"]["at_ms"]
                );
                assert!(evidence[0]["_meta"]["hide"]["at_ms"].is_u64());
                assert!(
                    matches!(asked.get("r1"), Some(HideCall::Letter { intent: Some(intent), .. }) if intent == "ok")
                );
                // The ledger's answer to the original completion, as in
                // the core's exact-envelope test.
                let HideCall::Letter { to, .. } = older.parts.get_mut("r1").unwrap() else {
                    unreachable!()
                };
                *to = Some("agent-5".into());
            }
            let sessions = if output == refused {
                json!({})
            } else {
                json!({"agent-5": {"pane_id": "w1:p5", "machine": "mac"}})
            };
            let frame = fields(&older, Form::Thread, sessions);
            let expected = if output == refused {
                Value::Null
            } else {
                json!("agent-5")
            };
            assert_eq!(frame["parts"]["r1"]["to"], expected);
            assert!(
                frame["updates"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|entry| entry["update"]["toolCallId"] != "r1"
                        || entry["update"]["sessionUpdate"] == "tool_call")
            );
            assert!(serde_json::to_vec(&frame).unwrap().len() + FRAME_REST_BYTES <= FRAME_LIMIT);
        }
    }

    #[test]
    fn history_results_stay_bounded_and_disappear_on_rewrite_or_reset() {
        let session = Session::new(&[]);
        session.append(&[session.human("Please reply.", 0)]);
        let (mut open, _) = session.open(Form::Thread);
        let page = Page {
            entries: (FIRST_ID..FIRST_ID + 3)
                .map(|id| {
                    Entry::new(
                        id,
                        json!({
                            "sessionUpdate": "tool_call_update", "status": "completed",
                            "toolCallId": format!("{id}-{}", "x".repeat(REPLY_HISTORY_BYTES / 2)),
                        }),
                    )
                })
                .collect(),
            ..Page::default()
        };
        {
            let mut history = open.older.lock().unwrap();
            history.remember_answers(&page);
            assert_eq!(
                history.answers.keys().copied().collect::<Vec<_>>(),
                [FIRST_ID + 2]
            );
            history.remember_answers(&Page {
                drop_from: Some(FIRST_ID + 2),
                ..Page::default()
            });
            assert!(history.answers.is_empty());
            history.remember_answers(&page);
            assert!(!history.answers.is_empty());
        }
        std::fs::rename(&session.path, session.path.with_extension("old")).unwrap();
        std::fs::write(
            &session.path,
            format!("{}\n", session.human("Another session record.", 0)),
        )
        .unwrap();
        assert_eq!(open.poll().unwrap(), Tail::Reset);
        drop(open);
        let (new, _) = session.open(Form::Thread);
        assert!(new.older.lock().unwrap().answers.is_empty());
    }

    #[test]
    fn pending_replies_keep_newer_calls_at_the_bound_and_leave_when_the_phone_lets_go() {
        let session = Session::new(&[]);
        session.append(&[session.human("Please reply.", 0)]);
        let (mut open, _) = session.open(Form::Thread);
        let call = |entry: u64, id: &str| Page {
            entries: vec![Entry {
                id: entry,
                update: json!({"sessionUpdate": "tool_call", "toolCallId": id}),
            }],
            parts: BTreeMap::from([(
                id.to_owned(),
                HideCall::Letter {
                    body: Some("x".repeat(REPLY_HISTORY_BYTES / 2)),
                    to: None,
                    letter_kind: None,
                    reply_to: Some("letter-7".into()),
                    intent: Some(id.into()),
                },
            )]),
            ..Page::default()
        };
        open.remember_replies(&call(FIRST_ID, "first"));
        open.remember_replies(&call(FIRST_ID + 1, "second"));
        open.remember_replies(&call(FIRST_ID - 1, "older"));
        assert_eq!(
            open.live.replies.keys().copied().collect::<Vec<_>>(),
            [FIRST_ID + 1]
        );
        open.remember_replies(&Page {
            entries: vec![Entry {
                id: FIRST_ID + 2,
                update: json!({
                    "sessionUpdate": "tool_call_update",
                    "toolCallId": "second",
                    "status": "completed",
                }),
            }],
            ..Page::default()
        });
        assert!(open.live.replies.is_empty());
        open.remember_replies(&call(FIRST_ID + 3, "dropped"));
        open.remember_replies(&Page {
            drop_from: Some(FIRST_ID + 3),
            ..Page::default()
        });
        assert!(open.live.replies.is_empty());
        open.remember_replies(&call(FIRST_ID + 4, "held"));
        assert!(!open.live.replies.is_empty());
        drop(open);
        let (reset, _) = session.open(Form::Thread);
        assert!(reset.live.replies.is_empty());
    }

    fn reply_call(session: &Session) -> String {
        session.record(
            "assistant",
            json!([{"type": "tool_use", "id": "r1", "name": "Bash",
                "input": {"command": "hide letter reply letter-7 --intent ok --body OK | head -c 20"}}]),
            1,
        )
    }

    fn assert_unsent_address(first: &Page) {
        let sent = fields(first, Form::Thread, json!({}));
        assert_eq!(sent["parts"]["r1"]["reply_to"], "letter-7");
        assert!(sent["parts"]["r1"]["to"].is_null());
        // The key the core matches the ledger by never reaches the phone.
        assert!(sent["parts"]["r1"].get("intent").is_none());
    }

    fn append_reply_result(session: &Session) {
        session.append(&[session.record(
            "user",
            json!([{"type": "tool_result", "tool_use_id": "r1", "content": "{\"ok\":true,\"value\":{"}]),
            120,
        )]);
    }

    fn assert_updated_address(open: &mut Transcript) {
        let Tail::Entries(mut answered) = open.poll().unwrap() else {
            panic!("an append reads on");
        };
        assert!(matches!(
            answered.parts.get("r1"),
            Some(HideCall::Letter { to: None, reply_to: Some(letter), intent: Some(intent), .. })
                if letter == "letter-7" && intent == "ok"
        ));
        // As the core addresses it (`Core::thread_sessions`).
        if let Some(HideCall::Letter { to, .. }) = answered.parts.get_mut("r1") {
            *to = Some("agent-5".to_owned());
        }
        let frame = fields(&answered, Form::Thread, json!({}));
        let updates = frame["updates"].as_array().unwrap();
        let mut reply_updates = updates
            .iter()
            .map(|entry| &entry["update"])
            .filter(|update| update["toolCallId"] == "r1");
        let result = reply_updates.next().expect("the original call's result");
        assert_eq!(result["sessionUpdate"], "tool_call_update");
        assert_eq!(result["status"], "completed");
        assert!(reply_updates.next().is_none());
        assert_eq!(frame["parts"]["r1"]["to"], "agent-5");
    }

    /// The agent's question already on the phone, answered after it opened:
    /// the answer is read where the question was, so the phone's question
    /// line says it, as the desktop's does.
    #[test]
    fn an_answer_to_a_question_the_phone_already_holds_reaches_it() {
        let session = Session::new(&[]);
        let ask = session.record(
            "assistant",
            json!([{"type": "tool_use", "id": "q1", "name": "AskUserQuestion", "input": {"questions": [
                {"question": "다음엔 무엇을 할까요?", "header": "다음", "multiSelect": false,
                 "options": [{"label": "테스트 추가", "description": ""}, {"label": "문서 정리", "description": ""}]}]}}]),
            2,
        );
        session.append(&[session.human("물어봐 줘", 1), ask]);
        let (mut open, page) = session.open(Form::Thread);
        assert!(
            page.entries
                .iter()
                .any(|entry| entry.update["toolCallId"] == "q1")
        );
        let answered = json!({
            "type": "user", "isSidechain": false, "uuid": "u-answer", "timestamp": "2026-10-30T12:00:03Z",
            "cwd": session.cwd, "sessionId": ID,
            "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "q1", "content": "answered"}]},
            "toolUseResult": {"questions": [], "answers": {"다음엔 무엇을 할까요?": "테스트 추가"}},
        });
        session.append(&[
            answered.to_string(),
            session.assistant("테스트를 더할게요", 4),
        ]);
        let Tail::Entries(appended) = open.poll().unwrap() else {
            panic!("the live page reads on");
        };
        let sent = fields_of_thread(&appended);
        let answers = sent["updates"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|entry| {
                (entry["update"]["toolCallId"] == "q1")
                    .then(|| entry["update"]["_meta"]["hide"]["answers"].clone())
            })
            .filter(|answers| !answers.is_null());
        assert_eq!(answers, Some(json!(["테스트 추가"])));
        assert_eq!(
            words(&appended).last().map(String::as_str),
            Some("테스트를 더할게요")
        );
        // What the phone already held stays as it was sent.
        let held = page.entries.last().unwrap().id;
        assert!(appended.drop_from.is_none_or(|id| id > held));
        assert_eq!(open.poll().unwrap(), Tail::Entries(Page::default()));
    }

    #[test]
    fn an_older_phone_is_sent_words_alone_cut_and_marked_and_an_interruption() {
        let session = Session::new(&[]);
        let long = "가".repeat(MESSAGE_CHARS + 500);
        session.append(&[
            session.human("고쳐 줘", 1),
            session.assistant(&long, 2),
            session.record(
                "user",
                json!([{"type": "text", "text": "[Request interrupted by user]"}]),
                3,
            ),
        ]);
        let (_, page) = session.open(Form::Messages);
        let fields = fields(&page, Form::Messages, Value::Null);
        assert!(
            fields.get("updates").is_none(),
            "an older phone reads no thread"
        );
        let sent: Vec<Message> = serde_json::from_value::<Vec<Value>>(fields["messages"].clone())
            .unwrap()
            .into_iter()
            .map(|message| Message {
                id: message["id"].as_u64().unwrap(),
                who: match message["who"].as_str().unwrap() {
                    "you" => "you",
                    "agent" => "agent",
                    _ => "stopped",
                },
                text: message["text"].as_str().unwrap().to_owned(),
                truncated: message["truncated"].as_bool().unwrap(),
                at_ms: message["at_ms"].as_u64().unwrap(),
                images: 0,
                files: Vec::new(),
            })
            .collect();
        assert_eq!(
            sent.iter().map(|message| message.who).collect::<Vec<_>>(),
            ["you", "agent", "stopped"]
        );
        assert_eq!(sent[1].text.chars().count(), MESSAGE_CHARS);
        assert!(sent[1].truncated);
        assert!(sent[0].at_ms > 0);
        let thread = fields_of_thread(&page);
        assert!(
            thread.get("messages").is_none(),
            "a phone that reads the thread reads no messages"
        );
        let cut = thread["updates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["update"]["sessionUpdate"] == "agent_message_chunk")
            .unwrap();
        assert!(
            cut["update"]["content"]["text"]
                .as_str()
                .unwrap()
                .ends_with('…')
        );
    }

    fn fields_of_thread(page: &Page) -> Map<String, Value> {
        fields(page, Form::Thread, json!({}))
    }

    /// Every word a tool call holds, each key of its input and of its marks
    /// included: its title, input, output, content, places and marks, but
    /// its own question and the operator's answer, which the phone is sent
    /// as the agent's words to the operator.
    fn tool_words(update: &Value, found: &mut Vec<String>) {
        fn strings(value: &Value, found: &mut Vec<String>) {
            match value {
                Value::String(text) => {
                    found.push(text.clone());
                    found.extend(text.lines().map(str::to_owned));
                }
                Value::Array(items) => items.iter().for_each(|item| strings(item, found)),
                Value::Object(fields) => fields.iter().for_each(|(key, item)| {
                    found.push(key.clone());
                    strings(item, found);
                }),
                _ => {}
            }
        }
        let Value::Object(fields) = update else {
            return;
        };
        for (key, value) in fields {
            match key.as_str() {
                "sessionUpdate" | "toolCallId" | "kind" | "status" => {}
                "_meta" => {
                    let mut meta = value.clone();
                    if let Some(hide) = meta["hide"].as_object_mut() {
                        for kept in ["question", "answers", "at_ms"] {
                            hide.remove(kept);
                        }
                    }
                    strings(&meta, found);
                }
                _ => strings(value, found),
            }
        }
    }

    /// The words of a frame a tool call could reach: every field of every
    /// call and part but the ids the reader gave them, and of a message
    /// every field but its words and its files' names.
    fn sent_values(fields: &Map<String, Value>) -> Value {
        let mut fields = Value::Object(fields.clone());
        for item in fields["updates"].as_array_mut().unwrap() {
            let update = &mut item["update"];
            // A message's words and the names of its files, and the ids the
            // reader names a message's, a thought's or a call's pieces by.
            if message_key(update).is_some() {
                update["content"]["text"] = json!("");
                update["content"]["name"] = json!("");
            }
            for id in ["messageId", "toolCallId"] {
                if update.get(id).is_some() {
                    update[id] = Value::Null;
                }
            }
            if let Some(hide) = update["_meta"]["hide"].as_object_mut() {
                hide.remove("question");
                hide.remove("answers");
            }
        }
        fields
    }

    /// The keys a frame of the thread is made of: its fields, an update's,
    /// a message's piece and marks, a call's and its marks, a place, a
    /// change, a question and an answer, a part's, and a session's place.
    const PROTOCOL_KEYS: &[&str] = &[
        "updates",
        "parts",
        "sessions",
        "drop_from",
        "id",
        "update",
        "sessionUpdate",
        "messageId",
        "content",
        "type",
        "text",
        "mimeType",
        "data",
        "name",
        "uri",
        "_meta",
        "hide",
        "origin",
        "from",
        "kind",
        "summary",
        "at_ms",
        "notice",
        "stopped",
        "reason",
        "turn_end",
        "toolCallId",
        "title",
        "status",
        "rawInput",
        "locations",
        "path",
        "oldText",
        "newText",
        "truncated",
        "question",
        "choices",
        "answers",
        "answered",
        "index",
        "answer",
        "entries",
        "to",
        "body",
        "letter_kind",
        "reply_to",
        "intent",
        "agent_id",
        "view",
        "target",
        "view_id",
        "mission",
        "pane_id",
        "machine",
        "picture",
    ];

    /// Every key of `value` but those of the parts' and the sessions' maps,
    /// whose keys are a call's id and a session's name.
    fn keys(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::Array(items) => items.iter().for_each(|item| keys(item, found)),
            Value::Object(fields) => fields.iter().for_each(|(key, item)| {
                found.push(key.clone());
                if matches!(key.as_str(), "parts" | "sessions") {
                    item.as_object()
                        .into_iter()
                        .flatten()
                        .for_each(|(_, inner)| keys(inner, found));
                } else {
                    keys(item, found);
                }
            }),
            _ => {}
        }
    }

    fn values(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::String(text) => found.push(text.clone()),
            Value::Array(items) => items.iter().for_each(|item| values(item, found)),
            Value::Object(fields) => fields.values().for_each(|item| values(item, found)),
            _ => {}
        }
    }

    /// c2: the frame a phone that reads the thread is sent from each agent's
    /// real session carries no piece of a command, a path, a diff, an output
    /// or a key the agent chose: a tool call leaves as its kind, its state,
    /// when it ran and tokens, while every change keeps its count of lines.
    #[test]
    fn commands_paths_diffs_and_output_never_leave_for_the_phone() {
        // The words the frame names on its own, as its keys and its fixed
        // values.
        let structure = [
            "text",
            "diff",
            "content",
            "type",
            "path",
            "oldText",
            "newText",
            "locations",
            "rawInput",
            "title",
            "hide",
            "_meta",
            "truncated",
            "messageId",
            "completed",
            "failed",
            "pending",
            "in_progress",
            "execute",
            "read",
            "edit",
            "search",
            "fetch",
            "think",
            "other",
            "delete",
            "move",
            "agent",
            "plan",
            "letter",
            "spawn",
            "view",
            "mission",
            "image",
            "resource_link",
            "data",
            "mimeType",
            "uri",
            "name",
            "image/png",
            "image/jpeg",
        ];
        for agent in [
            Agent::Claude,
            Agent::Codex,
            Agent::Pi,
            Agent::Omp,
            Agent::Grok,
            Agent::Antigravity,
        ] {
            let session = Session::real(agent);
            let (_, page) = session.open(Form::Thread);
            let mut secret = Vec::new();
            for entry in &page.entries {
                if message_key(&entry.update).is_none() {
                    tool_words(&entry.update, &mut secret);
                }
            }
            secret.push(session.cwd.to_str().unwrap().to_owned());
            secret.retain(|word| {
                let word = word.trim();
                !word.is_empty()
                    && !structure.contains(&word)
                    && !PROTOCOL_KEYS.contains(&word)
                    && !INPUT_KEYS.iter().any(|key| word.eq_ignore_ascii_case(key))
            });
            secret.sort();
            secret.dedup();
            let fields = fields_of_thread(&page);
            let updates = fields["updates"].as_array().unwrap();
            let calls = updates
                .iter()
                .map(|item| &item["update"])
                .filter(|update| update["toolCallId"].is_string())
                .collect::<Vec<_>>();
            assert!(!calls.is_empty(), "{agent:?}'s sample ran tools");
            let reachable = sent_values(&fields);
            let sent = reachable.to_string();
            let mut sent_words = Vec::new();
            values(&reachable, &mut sent_words);
            // Every key of the frame is one of the protocol's own, so a word
            // of a call never leaves as a key; the keys of the parts (call
            // ids) and of the sessions (names) are values, looked at as such.
            let mut shape = Vec::new();
            keys(&reachable, &mut shape);
            for key in &shape {
                assert!(
                    PROTOCOL_KEYS.contains(&key.as_str())
                        || INPUT_KEYS.iter().any(|kept| key.eq_ignore_ascii_case(kept)),
                    "{agent:?}: the key {key:?} is not the protocol's"
                );
            }
            for word in &secret {
                // A word too short to look for inside others, or one of
                // digits and hex alone (an id or a number, which a token or
                // a time holds by chance), is looked for as a whole value.
                let id_like = word
                    .chars()
                    .all(|char| char.is_ascii_hexdigit() || matches!(char, '-' | '.' | ':'));
                if word.trim().chars().count() >= 4 && !id_like {
                    assert!(
                        !sent.contains(word.as_str()),
                        "{agent:?}: {word:?} left for the phone"
                    );
                } else {
                    assert!(
                        !sent_words.contains(word),
                        "{agent:?}: {word:?} left for the phone"
                    );
                }
            }
            for call in &calls {
                assert_eq!(call.get("rawOutput"), None);
                // What the agent asks and the operator answers leaves in the
                // shape the phone reads and no other: words and choices'
                // names, answers as words.
                let hide = &call["_meta"]["hide"];
                for question in hide["question"].as_array().into_iter().flatten() {
                    let keys = question.as_object().unwrap().keys().collect::<Vec<_>>();
                    assert_eq!(keys, ["choices", "text"], "{agent:?}");
                    assert!(question["text"].is_string());
                    assert!(
                        question["choices"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .all(Value::is_string)
                    );
                }
                for answer in hide["answers"].as_array().into_iter().flatten() {
                    assert!(answer.is_string() || answer.is_null());
                }
                let marks = hide
                    .as_object()
                    .map(|marks| marks.keys().cloned().collect::<Vec<_>>())
                    .unwrap_or_default();
                assert!(
                    marks
                        .iter()
                        .all(|key| ["answers", "at_ms", "question", "truncated"]
                            .contains(&key.as_str())),
                    "{agent:?}: {marks:?}"
                );
                if call["sessionUpdate"] == "tool_call" {
                    assert_eq!(call["title"], "");
                    assert!(call.get("kind").is_none_or(Value::is_string));
                }
            }
            // A change keeps its lines' count and their equality, so the
            // phone counts it as the desktop does.
            let raw = page
                .entries
                .iter()
                .flat_map(|entry| {
                    entry.update["content"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                })
                .filter(|item| item["type"] == "diff")
                .collect::<Vec<_>>();
            let tokened = calls
                .iter()
                .flat_map(|call| call["content"].as_array().cloned().unwrap_or_default())
                .collect::<Vec<_>>();
            assert_eq!(raw.len(), tokened.len(), "{agent:?}");
            for (raw, tokened) in raw.iter().zip(&tokened) {
                let lines = |value: &Value| value.as_str().map(|text| text.split('\n').count());
                assert_eq!(lines(&raw["newText"]), lines(&tokened["newText"]));
                assert_eq!(lines(&raw["oldText"]), lines(&tokened["oldText"]));
            }
        }
    }

    #[test]
    fn a_call_keeps_only_the_input_keys_the_phone_reads() {
        let call = json!({
            "sessionUpdate": "tool_call", "toolCallId": "m", "title": "", "kind": "other", "status": "completed",
            "rawInput": {"command": "ls", "File_Path": "/a", "/secret/b.env": "x", "nested": {"/secret/c": "y"}},
        });
        let sent = redact_call(&call, false);
        assert_eq!(
            sent["rawInput"],
            json!({"command": token("ls"), "File_Path": token("/a")})
        );
        // The phone's rule reads the same keys (`SUBJECT_KEYS` of
        // `web/src/desk.ts`, after `command`).
        let desk = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/src/desk.ts"),
        )
        .unwrap();
        let line = desk
            .lines()
            .find(|line| line.starts_with("const SUBJECT_KEYS = ["))
            .unwrap();
        let read = line.split('"').skip(1).step_by(2).collect::<Vec<_>>();
        assert_eq!(read, INPUT_KEYS[1..]);
    }

    /// A page of changes too large for one frame stops short of it, and
    /// following past it reads the newest page anew rather than send a
    /// frame the relay would refuse; the rest waits for the phone's pull.
    #[test]
    fn a_page_of_large_changes_stays_within_one_frame_and_the_rest_waits_for_the_pull() {
        let session = Session::new(&[]);
        session.append(&[session.human("고쳐 줘", 1)]);
        let (mut open, _) = session.open(Form::Thread);
        let side = |mark: String| {
            (0..950)
                .map(|line| format!("{mark} {line}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mut lines = Vec::new();
        for edit in 0..6u32 {
            let id = format!("e{edit}");
            lines.push(session.record(
                "assistant",
                json!([{"type": "tool_use", "id": id, "name": "Edit", "input": {
                    "file_path": format!("{}/f{edit}.txt", session.cwd.display()),
                    "old_string": side(format!("old{edit}")), "new_string": side(format!("new{edit}")),
                }}]),
                10 + edit * 2,
            ));
            lines.push(session.record(
                "user",
                json!([{"type": "tool_result", "tool_use_id": id, "content": "ok"}]),
                11 + edit * 2,
            ));
        }
        lines.push(session.assistant("다 고쳤어요", 30));
        session.append(&lines);
        assert_eq!(open.poll().unwrap(), Tail::Reset);
        let (open, newest) = session.open(Form::Thread);
        let frame_len = |page: &Page| fields_of_thread(page).len_of_json();
        let edits = |page: &Page| {
            page.entries
                .iter()
                .filter(|entry| {
                    entry.update["sessionUpdate"] == "tool_call" && entry.update["kind"] == "edit"
                })
                .count()
        };
        assert!(
            frame_len(&newest) < FRAME_LIMIT,
            "{} bytes",
            frame_len(&newest)
        );
        assert!(edits(&newest) < 6, "the newest page stopped short");
        let (mut seen, mut before, pager) = (edits(&newest), newest.before, open.pager());
        while let Some(cursor) = before {
            let older = pager.before(cursor).unwrap();
            assert!(
                frame_len(&older) < FRAME_LIMIT,
                "{} bytes",
                frame_len(&older)
            );
            seen += edits(&older);
            before = older.before;
        }
        assert_eq!(seen, 6);
    }

    trait JsonLen {
        fn len_of_json(&self) -> usize;
    }

    impl JsonLen for Map<String, Value> {
        fn len_of_json(&self) -> usize {
            serde_json::to_string(self).unwrap().len()
        }
    }

    /// What was read of a session before it was replaced is never sent for
    /// a pull: the pull is refused and the next poll reads the newest page.
    #[test]
    fn an_older_page_is_not_sent_from_a_source_replaced_since_it_was_read() {
        let session = Session::new(&[]);
        let lines = (0..70)
            .map(|index| session.assistant(&format!("m{index}"), index))
            .collect::<Vec<_>>();
        session.append(&lines);
        let (mut open, newest) = session.open(Form::Thread);
        std::fs::write(&session.path, "").unwrap();
        let other = (0..70)
            .map(|index| session.assistant(&format!("other {index}"), 100 + index))
            .collect::<Vec<_>>();
        session.append(&other);
        assert_eq!(
            open.pager().before(newest.before.unwrap()),
            Err(ReadError::Refused("conversation_cursor_stale".to_owned()))
        );
        assert_eq!(open.poll().unwrap(), Tail::Reset);
    }

    /// The largest message the reader keeps, in words that escape at six
    /// bytes a character, reaches the phone in one frame cut and marked, and
    /// what the agent writes next follows it.
    #[test]
    fn the_largest_message_reaches_the_phone_in_one_frame_and_what_follows_it_too() {
        let session = Session::new(&[]);
        session.append(&[session.human("시작", 1)]);
        let (mut open, _) = session.open(Form::Thread);
        session.append(&[session.assistant(&"\u{1}".repeat(MESSAGE_CHARS + 10), 2)]);
        let Tail::Entries(page) = open.poll().unwrap() else {
            panic!("one message reads on");
        };
        let fields = fields_of_thread(&page);
        assert!(
            fields.len_of_json() < FRAME_BYTES,
            "{} bytes",
            fields.len_of_json()
        );
        let text = fields["updates"][0]["update"]["content"]["text"]
            .as_str()
            .unwrap();
        assert!(text.ends_with('…'));
        session.append(&[session.assistant("다음", 3)]);
        let Tail::Entries(next) = open.poll().unwrap() else {
            panic!("the next message reads on");
        };
        assert_eq!(words(&next), ["다음"]);
    }

    /// Words that escape at six bytes a character.
    fn widest(chars: usize) -> String {
        "\u{1}".repeat(chars)
    }

    /// A question call at every cap at once: 2,000 new files of one line
    /// each, input at its widest, eight questions of the longest words,
    /// choices and ids, and the longest answers, keyed and not.
    fn widest_call(id: &str) -> Value {
        let questions = (0..QUESTIONS * 2)
            .map(|at| json!({
                "text": widest(QUESTION_CHARS * 3), "id": format!("{}{at}", widest(ID_CHARS * 2)),
                "choices": (0..QUESTIONS * 2).map(|_| widest(CHOICE_CHARS * 3)).collect::<Vec<_>>(),
            }))
            .collect::<Vec<_>>();
        json!({
            "sessionUpdate": "tool_call", "toolCallId": format!("{id}{}", widest(ID_CHARS * 2)),
            "title": widest(1_000), "kind": "edit", "status": "completed",
            "rawInput": {"command": widest(5_000), "path": (0..INPUT_ITEMS).map(|at| vec![widest(50 + at); INPUT_ITEMS]).collect::<Vec<_>>()},
            "locations": (0..INPUT_ITEMS * 2).map(|at| json!({"path": format!("/{at}")})).collect::<Vec<_>>(),
            "content": (0..CALL_TOKENS).map(|at| json!({"type": "diff", "path": format!("/new/{at}"), "oldText": null, "newText": "x"})).collect::<Vec<_>>(),
            "_meta": {"hide": {
                "at_ms": u64::MAX, "question": questions,
                "answers": (0..QUESTIONS * 2).map(|_| widest(ANSWER_CHARS * 3)).collect::<Vec<_>>(),
                "answered": (0..QUESTIONS * 2).map(|at| json!({"text": widest(QUESTION_CHARS * 3 + at), "answer": widest(ANSWER_CHARS * 3)})).collect::<Vec<_>>(),
            }},
        })
    }

    /// The reviewer's call at every cap, sent through the real redaction:
    /// within its bytes, marked cut, and still the agent's whole question.
    #[test]
    fn a_call_at_every_cap_stays_within_its_bytes_and_keeps_its_question() {
        let sent = redact_call(&widest_call("q"), false);
        let bytes = sent.to_string().len();
        assert!(bytes <= CALL_BYTES, "{bytes} bytes");
        assert_eq!(sent["_meta"]["hide"]["truncated"], true);
        assert_eq!(sent["content"], json!([]));
        assert_eq!(
            sent["_meta"]["hide"]["question"].as_array().unwrap().len(),
            QUESTIONS
        );
        assert_eq!(
            sent["_meta"]["hide"]["answered"].as_array().unwrap().len(),
            QUESTIONS
        );
        assert_eq!(
            sent["toolCallId"].as_str().unwrap().len(),
            24,
            "a long id leaves as its token"
        );
    }

    /// A page of the largest item of every kind (a call at every cap, a
    /// message at its longest with the longest marks, a Hide call whose part
    /// has the longest body and names), with every session placed at the
    /// longest names: each frame stays within what the relay carries, each
    /// page carries at least one item, and the pages together carry them all.
    #[test]
    fn frames_of_the_largest_items_stay_within_the_relays_and_carry_every_item() {
        let mut updates = Vec::new();
        let mut parts = BTreeMap::new();
        for at in 0..4 {
            updates.push(widest_call(&format!("c{at}")));
            updates.push(json!({
                "sessionUpdate": "agent_message_chunk", "messageId": format!("m{at}{}", widest(ID_CHARS * 2)),
                "content": {"type": "text", "text": widest(MESSAGE_CHARS * 2)},
                "_meta": {"hide": {"from": widest(NAME_CHARS * 2), "kind": widest(NAME_CHARS * 2), "summary": widest(SUMMARY_CHARS * 2), "origin": "letter", "at_ms": u64::MAX, "notice": {"name": widest(NAME_CHARS * 2), "stopped": true, "reason": widest(NAME_CHARS * 2)}}},
            }));
            let letter = format!("l{at}{}", widest(ID_CHARS * 2));
            updates.push(json!({"sessionUpdate": "tool_call", "toolCallId": letter, "title": "", "kind": "execute", "status": "completed", "_meta": {"hide": {"at_ms": u64::MAX}}}));
            parts.insert(
                letter,
                HideCall::Letter {
                    to: Some(widest(NAME_CHARS * 2)),
                    body: Some(widest(MESSAGE_CHARS * 2)),
                    letter_kind: Some(widest(NAME_CHARS * 2)),
                    reply_to: Some(widest(NAME_CHARS * 2)),
                    intent: None,
                },
            );
        }
        for update in &updates {
            assert!(
                sent_len(update, &parts) <= ITEM_BYTES,
                "{} bytes",
                sent_len(update, &parts)
            );
        }
        let sessions = (0..SESSIONS)
            .map(|index| (format!("{index}{}", widest(NAME_CHARS)), json!({"pane_id": "w9J:p1JY", "machine": "14ad0319-60d7-5a7c-ae5a-f71550dc8a60"})))
            .collect::<Map<_, _>>();
        let (mut rest, mut carried) = (updates.clone(), 0);
        while !rest.is_empty() {
            let start = page_start(&rest, &parts).unwrap_or(0);
            assert!(start < rest.len(), "a page carries at least one item");
            let taken = rest.split_off(start);
            carried += taken.len();
            let page = Page {
                entries: taken
                    .into_iter()
                    .enumerate()
                    .map(|(at, update)| Entry {
                        id: FIRST_ID + at as u64,
                        update,
                    })
                    .collect(),
                parts: parts.clone(),
                ..Page::default()
            };
            let mut frame = json!({
                "type": "conversation", "device_id": "14ad0319-60d7-5a7c-ae5a-f71550dc8a60", "pane_id": "w9J:p1JY",
                "state": "ok", "mode": "older", "before": u64::MAX, "drop_from": u64::MAX, "running": {"kind": "command", "since_ms": u64::MAX},
            });
            // Only the parts of the page's own calls go with it.
            let own = page
                .entries
                .iter()
                .filter_map(|entry| entry.update["toolCallId"].as_str())
                .collect::<Vec<_>>();
            let page = Page {
                parts: parts
                    .iter()
                    .filter(|(id, _)| own.contains(&id.as_str()))
                    .map(|(id, part)| (id.clone(), part.clone()))
                    .collect(),
                ..page
            };
            for (name, value) in fields(&page, Form::Thread, Value::Object(sessions.clone())) {
                frame[name] = value;
            }
            let bytes = frame.to_string().len();
            assert!(bytes <= FRAME_LIMIT, "{bytes} bytes");
        }
        assert_eq!(carried, updates.len());
    }

    /// A frame of `page` as the relay carries it: its fields with every
    /// session placed at the longest names, beside the frame's own fields at
    /// their longest.
    fn frame_len(page: &Page) -> usize {
        let sessions = (0..SESSIONS)
            .map(|index| (format!("{index}{}", widest(NAME_CHARS)), json!({"pane_id": "w9J:p1JY", "machine": "14ad0319-60d7-5a7c-ae5a-f71550dc8a60"})))
            .collect::<Map<_, _>>();
        let mut frame = json!({
            "type": "conversation", "device_id": "14ad0319-60d7-5a7c-ae5a-f71550dc8a60", "pane_id": "w9J:p1JY",
            "state": "ok", "mode": "older", "before": u64::MAX, "drop_from": u64::MAX, "running": {"kind": "command", "since_ms": u64::MAX},
        });
        for (name, value) in fields(page, Form::Thread, Value::Object(sessions)) {
            frame[name] = value;
        }
        frame.to_string().len()
    }

    /// The reviewer's record: a Grok prompt with a small GIF whose type runs
    /// as long as the reader keeps a line, which sent as written would carry
    /// the frame past the relay's limit. The photo reaches the phone, its
    /// type cut as a name, within one frame.
    #[test]
    fn a_photo_whose_type_runs_to_the_readers_line_reaches_the_phone_within_one_frame() {
        let session = Session::real(Agent::Grok);
        // 262,117 bytes with its newline, as the reviewer's: within the
        // 262,144 the reader keeps of a line.
        let mime = format!("image/gif;name={}", "x".repeat(261_834));
        let line = json!({"timestamp": 1_793_362_900u64, "method": "session/update", "params": {
            "sessionId": "01a18cbf-c706-7260-9188-d8a0c2fd7c59",
            "update": {"sessionUpdate": "user_message_chunk", "content": {
                "type": "image", "mimeType": mime, "data": "R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7",
            }},
        }})
        .to_string();
        assert_eq!(line.len() + 1, 262_117);
        assert!(line.len() < hide_session::SESSION_LINE_LIMIT_BYTES);
        session.append(&[line]);
        let (_, page) = session.open(Form::Thread);
        let bytes = frame_len(&page);
        assert!(bytes <= FRAME_LIMIT, "{bytes} bytes");
        let fields = fields_of_thread(&page);
        let photo = fields["updates"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| &item["update"]["content"])
            .find(|content| content["type"] == "image")
            .expect("the photo reaches the phone");
        assert_eq!(photo["mimeType"], json!(cut(&mime, NAME_CHARS)));
    }

    /// Pages of items drawn at random from every kind the phone is sent,
    /// each field at a random width up to well past its cap and with a
    /// field no record writes today: each item leaves within its bytes, an
    /// item past them as its cut mark, each frame within the relay's limit,
    /// each page carries at least one item and the pages carry them all.
    #[test]
    fn every_frame_stays_within_the_relays_limit_whatever_its_items_carry() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = move |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % below as u64).unwrap()
        };
        for _ in 0..16 {
            let mut updates = Vec::new();
            let mut parts = BTreeMap::new();
            for at in 0..=next(10) {
                let wide = |width: usize| match width % 2 {
                    0 => widest(width),
                    _ => "x".repeat(width),
                };
                let id = format!("{at}{}", wide(next(3 * ID_CHARS)));
                let said = ["user_message_chunk", "agent_message_chunk"][next(2)];
                let mut update = match next(7) {
                    0 => json!({"sessionUpdate": said, "messageId": id,
                        "content": {"type": "text", "text": wide(next(3 * MESSAGE_CHARS))},
                        "_meta": {"hide": {"from": wide(next(3 * NAME_CHARS)), "kind": wide(next(3 * NAME_CHARS)), "summary": wide(next(3 * SUMMARY_CHARS)), "origin": "letter", "at_ms": u64::MAX}}}),
                    1 => json!({"sessionUpdate": "user_message_chunk", "messageId": id,
                        "content": {"type": "image", "mimeType": wide(next(3 * MESSAGE_CHARS)), "data": wide(next(3 * MESSAGE_CHARS))}}),
                    2 => json!({"sessionUpdate": "agent_message_chunk", "messageId": id,
                        "content": {"type": "resource_link", "name": wide(next(3 * MESSAGE_CHARS)), "uri": wide(next(MESSAGE_CHARS)), "mimeType": wide(next(3 * MESSAGE_CHARS))}}),
                    3 => widest_call(&id),
                    4 => {
                        parts.insert(
                            id.clone(),
                            HideCall::Letter {
                                to: Some(wide(next(3 * NAME_CHARS))),
                                body: Some(wide(next(3 * MESSAGE_CHARS))),
                                letter_kind: Some(wide(next(3 * NAME_CHARS))),
                                reply_to: Some(wide(next(3 * NAME_CHARS))),
                                intent: None,
                            },
                        );
                        json!({"sessionUpdate": "tool_call", "toolCallId": id, "title": wide(next(MESSAGE_CHARS)), "kind": "execute", "status": wide(next(3 * NAME_CHARS))})
                    }
                    5 => {
                        json!({"sessionUpdate": "agent_thought_chunk", "messageId": id, "content": {"type": "text", "text": wide(next(3 * MESSAGE_CHARS))}})
                    }
                    _ => {
                        json!({"sessionUpdate": "plan", "entries": [{"content": wide(next(3 * MESSAGE_CHARS))}]})
                    }
                };
                update["_meta"]["hide"]["unknown"] = json!(wide(next(MESSAGE_CHARS)));
                let sent = Sent::of(&update, &parts, Form::ThreadTurnEnds).unwrap();
                assert!(sent.len() <= ITEM_BYTES, "{} bytes", sent.len());
                // Whatever an item holds, what leaves of it fits.
                let raw = Sent {
                    update: update.clone(),
                    part: Some((id.clone(), json!(wide(next(3 * MESSAGE_CHARS))))),
                };
                let past = raw.len() > ITEM_BYTES;
                let fit = raw.fit();
                assert!(fit.len() <= ITEM_BYTES, "{} bytes", fit.len());
                assert_eq!(fit.update["_meta"]["hide"]["truncated"] == true, past);
                updates.push(update);
            }
            let (mut rest, mut carried) = (updates.clone(), 0);
            while !rest.is_empty() {
                let start = page_start(&rest, &parts).unwrap_or(0);
                assert!(start < rest.len(), "a page carries at least one item");
                let taken = rest.split_off(start);
                carried += taken.len();
                let page = Page {
                    entries: taken
                        .into_iter()
                        .enumerate()
                        .map(|(at, update)| Entry {
                            id: FIRST_ID + at as u64,
                            update,
                        })
                        .collect(),
                    parts: parts.clone(),
                    ..Page::default()
                };
                let bytes = frame_len(&page);
                assert!(bytes <= FRAME_LIMIT, "{bytes} bytes");
            }
            assert_eq!(carried, updates.len());
        }
    }

    /// An answer a later page named by its question's id or words finds that
    /// question and no other, though two ids, or two questions' words, read
    /// alike once cut for the phone.
    #[test]
    fn an_answer_a_later_page_names_finds_its_question_and_no_other() {
        let id = |end: &str| format!("{}{end}", "k".repeat(ID_CHARS * 2));
        let words = |end: &str| format!("{}{end}", "어느 쪽".repeat(QUESTION_CHARS));
        let asked = redact_call(
            &json!({"sessionUpdate": "tool_call", "toolCallId": "q", "kind": "other", "status": "pending", "_meta": {"hide": {"question": [
                {"text": "첫째", "id": id("1"), "choices": ["A"]}, {"text": "둘째", "id": id("2"), "choices": ["B"]},
                {"text": words("1"), "choices": ["C"]}, {"text": words("2"), "choices": ["D"]},
            ]}}}),
            false,
        );
        let answered = redact_call(
            &json!({"sessionUpdate": "tool_call_update", "toolCallId": "q", "_meta": {"hide": {"answered": [
                {"id": id("2"), "answer": "B"}, {"text": words("2"), "answer": "D"}, {"index": 0, "answer": "A"},
            ]}}}),
            false,
        );
        let keys = asked["_meta"]["hide"]["question"]
            .as_array()
            .unwrap()
            .iter()
            .map(|question| question["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        let shown = asked["_meta"]["hide"]["question"].as_array().unwrap();
        assert_eq!(
            shown[2]["text"], shown[3]["text"],
            "the words read alike once cut"
        );
        assert_eq!(
            keys.iter().collect::<std::collections::BTreeSet<_>>().len(),
            4
        );
        let named = answered["_meta"]["hide"]["answered"].as_array().unwrap();
        assert_eq!(named[0], json!({"id": keys[1], "answer": "B"}));
        assert_eq!(named[1], json!({"id": keys[3], "answer": "D"}));
        assert_eq!(named[2], json!({"index": 0, "answer": "A"}));
    }

    /// A session long enough that what a pull serves of the page read
    /// before lies past the first page read again from where that page
    /// begins: unchanged, every pull walks back to the start within one
    /// frame; changed past that first page, the pull is refused and the next
    /// poll reads the newest page anew.
    #[test]
    fn an_older_page_is_proved_to_its_end_before_it_is_sent() {
        let session = Session::new(&[]);
        let filler = "x".repeat(19_000);
        let lines = (0..75)
            .map(|index| session.assistant(&format!("m{index:02} {filler}"), index))
            .collect::<Vec<_>>();
        session.append(&lines);
        let index = |page: &Page| -> usize { words(page)[0][1..3].parse().unwrap() };

        let (open, newest) = session.open(Form::Thread);
        let (pager, mut before, mut first) = (open.pager(), newest.before, index(&newest));
        while let Some(cursor) = before {
            let older = pager.before(cursor).unwrap();
            assert!(fields_of_thread(&older).len_of_json() < FRAME_BYTES);
            assert_eq!(
                *words(&older).last().unwrap(),
                format!("m{:02} {filler}", first - 1)
            );
            first = index(&older);
            before = older.before;
        }
        assert_eq!(first, 0);

        let (mut open, newest) = session.open(Form::Thread);
        let held_from = open.older.lock().unwrap().held[0]["content"]["text"]
            .as_str()
            .unwrap()[..3]
            .to_owned();
        let served = index(&newest) - 1;
        // From where the held page begins to the message the pull serves is
        // more than one forward page.
        let start: usize = held_from[1..3].parse().unwrap();
        assert!((served - start) * 19_000 > hide_session::thread::THREAD_TAIL_BYTES as usize);
        let target = format!("m{served:02} {filler}");
        let changed = format!("m{served:02} y{}", &filler[1..]);
        let text = std::fs::read_to_string(&session.path).unwrap();
        std::fs::write(&session.path, text.replacen(&target, &changed, 1)).unwrap();
        assert_eq!(
            open.pager().before(newest.before.unwrap()),
            Err(ReadError::Refused("conversation_cursor_stale".to_owned()))
        );
        assert_eq!(open.poll().unwrap(), Tail::Reset);
    }

    #[test]
    fn a_call_past_its_tokens_says_it_changed_files_and_not_by_how_much() {
        let lines = (0..CALL_TOKENS + 1)
            .map(|line| format!("line {line}"))
            .collect::<Vec<_>>()
            .join("\n");
        let call = json!({
            "sessionUpdate": "tool_call", "toolCallId": "e", "title": "Write a.txt", "kind": "edit", "status": "completed",
            "locations": [{"path": "/secret/a.txt"}],
            "content": [{"type": "diff", "path": "/secret/a.txt", "oldText": null, "newText": lines}],
        });
        let sent = redact_call(&call, false);
        assert_eq!(sent["content"], json!([]));
        assert_eq!(sent["_meta"]["hide"]["truncated"], true);
        assert_eq!(sent["locations"][0]["path"], json!(token("/secret/a.txt")));
        assert_eq!(
            token("/secret/a.txt").len(),
            24,
            "a token's length says nothing of its word"
        );
    }

    #[test]
    fn a_letter_the_session_received_reaches_the_phone_as_a_letter_not_the_operators_words() {
        let session = Session::new(&[]);
        session.append(&[session.human(
            "🦉 m110-mini-journey 답장: 실행 부분 앞에 확인을 넣었어요 · hide inbox",
            1,
        )]);
        let (_, page) = session.open(Form::Thread);
        let fields = fields_of_thread(&page);
        let letter = &fields["updates"][0]["update"];
        assert_eq!(letter["_meta"]["hide"]["origin"], "letter");
        assert_eq!(letter["_meta"]["hide"]["from"], "m110-mini-journey");
    }

    /// Hide's ring for a delegated session's end reaches the phone as that
    /// end, which it draws on the rail as the desktop does, not as a letter
    /// from Hide. The end is a mark added beside the letter's own, which come
    /// as before, so an older phone that knows no end still draws the ring as
    /// Hide's letter and `PHONE_PROTOCOL` stays.
    #[test]
    fn a_delegated_sessions_end_reaches_the_phone_as_its_end() {
        let session = Session::new(&[]);
        session.append(&[
            session.human("🦉 Hide 진행: ✓ agent-two", 1),
            session.human("🦉 Hide progress: ■ deploy (error) · hide inbox", 2),
        ]);
        let (_, page) = session.open(Form::Thread);
        let fields = fields_of_thread(&page);
        let notice = |at: usize| fields["updates"][at]["update"]["_meta"]["hide"]["notice"].clone();
        assert_eq!(
            notice(0),
            json!({"name": "agent-two", "stopped": false, "reason": null})
        );
        assert_eq!(
            notice(1),
            json!({"name": "deploy", "stopped": true, "reason": "error"})
        );
        let hide = &fields["updates"][0]["update"]["_meta"]["hide"];
        assert_eq!(hide["origin"], "letter");
        assert_eq!(hide["from"], "Hide");
        assert_eq!(hide["summary"], "✓ agent-two");
    }

    /// Where background work ended reaches a phone only when it failed, as
    /// its kind and result: never its description, command, exit code or
    /// what a subagent handed back, never a success, and nothing at all to a
    /// bundle that would count it as one of the run's calls.
    #[test]
    fn a_background_end_reaches_a_phone_that_draws_it_only_as_a_failures_kind_and_result() {
        let end = |result: &str| {
            json!({"sessionUpdate": "tool_call", "toolCallId": "bg:b0wlj5i7x", "title": "Wait for the build",
                "kind": "execute", "status": if result == "failed" { "failed" } else { "completed" },
                "content": [{"type": "content", "content": {"type": "text", "text": "secret output"}}],
                "_meta": {"hide": {"at_ms": 7, "background_end": {"kind": "command", "result": result,
                    "exit_code": 255, "description": "Wait for the build", "call": "toolu_1"}}}})
        };
        let parts = BTreeMap::new();
        assert_eq!(
            redact(&end("failed"), &parts, Form::ThreadTurnEnds),
            Some(
                json!({"sessionUpdate": "tool_call", "toolCallId": wire_id("bg:b0wlj5i7x"), "title": "",
                "status": "failed", "_meta": {"hide": {"at_ms": 7, "background_end": {"kind": "command", "result": "failed"}}}})
            )
        );
        assert_eq!(redact(&end("ended"), &parts, Form::ThreadEnds), None);
        assert_eq!(redact(&end("stopped"), &parts, Form::ThreadEnds), None);
        assert_eq!(redact(&end("failed"), &parts, Form::Thread), None);
        let mut kindless = end("failed");
        kindless["_meta"]["hide"]["background_end"]
            .as_object_mut()
            .unwrap()
            .remove("kind");
        assert_eq!(redact(&kindless, &parts, Form::ThreadEnds), None);
    }

    /// Where a turn was cut short reaches a phone that draws the end line as
    /// its id, its time and why, nothing more; an older thread bundle is sent
    /// the operator's stop as the `interrupted` words it drew, and no
    /// refusal, which it never drew (with-hide/hide#3676 review O3).
    #[test]
    fn a_turns_cut_reaches_a_phone_as_its_mark_alone() {
        let cut = |reason: &str| {
            json!({"sessionUpdate": "tool_call_update", "toolCallId": "turn_end:t1",
                "_meta": {"hide": {"at_ms": 7, "turn_end": {"reason": reason}}}})
        };
        let parts = BTreeMap::new();
        for reason in ["interrupted", "error", "limit"] {
            assert_eq!(
                redact(&cut(reason), &parts, Form::ThreadTurnEnds),
                Some(cut(reason))
            );
        }
        let old = json!({"sessionUpdate": "user_message_chunk", "messageId": wire_id("turn_end:t1"),
            "content": {"type": "text", "text": "[Request interrupted by user]"},
            "_meta": {"hide": {"origin": "interrupted", "at_ms": 7}}});
        for form in [Form::ThreadEnds, Form::Thread] {
            assert_eq!(redact(&cut("interrupted"), &parts, form), Some(old.clone()));
            assert_eq!(redact(&cut("limit"), &parts, form), None);
        }
        assert_eq!(
            Form::of(&json!({"thread": true, "background_end": true, "turn_end": true})),
            Form::ThreadTurnEnds
        );
        assert_eq!(
            Form::of(&json!({"thread": true, "background_end": true})),
            Form::ThreadEnds
        );
    }

    /// Where the agent compacted reaches every phone that reads the thread as
    /// the reader wrote it: its id, its time and the mark, nothing more.
    #[test]
    fn a_compaction_reaches_a_phone_as_its_mark_alone() {
        let compaction = json!({"sessionUpdate": "tool_call_update", "toolCallId": "compaction:7",
            "_meta": {"hide": {"at_ms": 7, "compaction": true}}});
        let parts = BTreeMap::new();
        for form in [Form::ThreadTurnEnds, Form::ThreadEnds, Form::Thread] {
            assert_eq!(
                redact(&compaction, &parts, form).as_ref(),
                Some(&compaction)
            );
        }
    }

    /// Where background work started stays on the Mac: no phone, whatever it
    /// draws, is sent the mark a screen joins to the end.
    /// The phone opens the conversation where the core says it went on, anew
    /// from the open one, and its letters stay the pane's own session's.
    #[test]
    fn a_conversation_that_went_on_in_a_background_session_is_read_there() {
        let own = Source {
            agent: Agent::Claude,
            identity: SessionIdentity::id("own".to_owned()),
            cwd: None,
            continued_in: None,
        };
        let moved = own.clone().read_in(Some("background".to_owned()));
        assert_ne!(own, moved);
        for (source, read) in [(&own, "own"), (&moved, "background")] {
            let request = source.thread_request(AccountKey::Default);
            assert_eq!(
                (
                    request.reference_kind.as_str(),
                    request.reference_value.as_str()
                ),
                ("id", read)
            );
            assert_eq!(source.session(), "own");
            // The pane's row names the conversation by its own session, and
            // a phone draws a copy only where the two names are one.
            let row = super::super::projection::conversation_name("own");
            assert!(row.is_some());
            assert_eq!(source.name(), row);
        }
    }

    #[test]
    fn where_background_work_started_reaches_no_phone() {
        let start = json!({"sessionUpdate": "tool_call_update", "toolCallId": "bg:task-3",
            "_meta": {"hide": {"at_ms": 7, "background_start": {"kind": "command", "description": "sleep 90", "call": "c1"}}}});
        let parts = BTreeMap::new();
        assert_eq!(redact(&start, &parts, Form::ThreadTurnEnds), None);
        assert_eq!(redact(&start, &parts, Form::Thread), None);
    }

    /// A Claude Code session's background end, read from its own record,
    /// reaches the frame of a phone that says it draws one, and no other.
    #[test]
    fn a_claude_code_background_failure_reaches_only_a_phone_that_draws_it() {
        let session = Session::new(&[]);
        let notice = |status: &str, summary: &str, id: &str| {
            format!(
                "<task-notification>\n<task-id>{id}</task-id>\n<tool-use-id>toolu_{id}</tool-use-id>\n<status>{status}</status>\n<summary>{summary}</summary>\n</task-notification>"
            )
        };
        session.append(&[
            session.record(
                "user",
                json!(notice(
                    "failed",
                    "Background command \"Build\" failed with exit code 1",
                    "b1"
                )),
                1,
            ),
            session.record(
                "user",
                json!(notice(
                    "completed",
                    "Background command \"Lint\" completed (exit code 0)",
                    "b2"
                )),
                2,
            ),
        ]);
        let ends = |form: Form| {
            let (_, page) = session.open(form);
            fields(&page, form, json!({}))["updates"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|entry| {
                    entry["update"]["_meta"]["hide"]
                        .get("background_end")
                        .cloned()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ends(Form::ThreadEnds),
            [json!({"kind": "command", "result": "failed"})]
        );
        assert!(ends(Form::Thread).is_empty());
    }

    /// A phone draws background ends only when its `open` says so, beside
    /// `thread`; an older bundle, which says neither, stays on messages.
    #[test]
    fn a_phone_is_sent_background_ends_only_when_its_open_says_it_draws_them() {
        assert_eq!(Form::of(&json!({"type": "open"})), Form::Messages);
        assert_eq!(Form::of(&json!({"background_end": true})), Form::Messages);
        assert_eq!(Form::of(&json!({"thread": true})), Form::Thread);
        assert_eq!(
            Form::of(&json!({"thread": true, "background_end": false})),
            Form::Thread
        );
        assert_eq!(
            Form::of(&json!({"thread": true, "background_end": true})),
            Form::ThreadEnds
        );
    }
}

//! One agent session read as a thread of ACP session updates (PRD
//! session-thread-acp): the operator's messages and images, the agent's
//! answers and thoughts, tool calls with their results, and plans, in the
//! shape of the Agent Client Protocol's `session/update` notifications.
//!
//! Every format is read from the agent's own records, never through an ACP
//! adapter's `session/load`, which writes to the session it loads (D-03).
//! The read writes nothing.
//!
//! Each record format has one converter, chosen by [`reader`], which matches
//! every [`SessionFormat`]: a new format does not compile until it has a
//! converter or is declared unreadable here, and the adapter row's `thread`
//! capability must agree with that choice (`tests/it/thread.rs`). A converter
//! reads one record and tells the builder ([`build::Thread`]) what it holds;
//! only the builder makes ACP values.
//!
//! Pages run newest first. A page is at most [`THREAD_PAGE_BYTES`] of whole
//! records, given in record order; its [`ThreadPage::before`] cursor reads the
//! page before it. The page a session is still writing is read forward from
//! its start ([`ThreadRead::From`]), at most [`THREAD_TAIL_BYTES`] past it,
//! so a reader that follows a working session reads the same records again
//! only from where its last whole page ended.

use crate::account::Accounts;
use crate::source::SessionFile;
use crate::source::window::Witness;
use hide_agent_adapter::AccountKey;
use std::collections::BTreeMap;
use std::io::{Seek, SeekFrom};
use std::path::Path;

use hide_agent_adapter::{LaunchChoice, SessionFormat};
use serde_json::Value;

use crate::{Agent, ReadRefusal, SessionReadScope};

pub use agent_client_protocol_schema::v1 as acp;

mod antigravity;
mod build;
mod choice;
mod claude;
mod codex;
mod cursor;
mod gjc;
mod grok;
mod hermes;
mod hide_call;
mod opencode;
mod pi;

pub use choice::{Field, PageChoice, Ran, Replied, Replies, SessionChoice, Taken, Unread};
pub use hide_call::{
    HideCall, LetterAnswer, ViewKind, hide_call, letter_addressee, letter_refused, opened_view,
    recorded_syntax, spawned_agent,
};

use crate::source::frame::{Forward, Frame};
use build::Thread;

/// The most record bytes one page reads; a record longer than this is
/// passed over and counted as `line_capacity`.
pub const THREAD_PAGE_BYTES: u64 = 4 * 1024 * 1024;
/// The record bytes past which a forward page ends, at the next record a
/// page may begin at: the page a session is still writing stays this small,
/// so reading it again costs this much and not a whole page.
pub const THREAD_TAIL_BYTES: u64 = 512 * 1024;
/// The block a forward page reads at a time.
const THREAD_BLOCK_BYTES: usize = 64 * 1024;
/// How many of the session's first records the header is looked for in.
const HEADER_RECORDS: usize = 8;
/// The most characters one message, output or file side keeps; past it the
/// text is cut and marked `_meta.hide.truncated`.
pub const TEXT_LIMIT_CHARS: usize = 20_000;
/// The most base64 bytes one image keeps; a larger image keeps its type and
/// size and leaves its data out, marked `_meta.hide.truncated`.
pub const IMAGE_LIMIT_BYTES: usize = 2 * 1024 * 1024;

/// Where the page before a [`ThreadPage`] ends, for the session it came from.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ThreadCursor {
    /// A record boundary: a byte offset in a session file, or the place of a
    /// message in a session kept as rows (`crate::rows`).
    position: u64,
    /// The file the position belongs to; a file replaced at the same path
    /// refuses the cursor instead of reading from a stranger's boundary. For
    /// an agent whose file is known by its header alone it also holds what
    /// stood before the position (`source::window::Witness`).
    incarnation: String,
}

impl ThreadCursor {
    /// Whether the cursor stands at the session's first record.
    pub fn at_start(&self) -> bool {
        self.position == 0
    }

    /// The record boundary's byte offset in its file.
    pub fn position(&self) -> u64 {
        self.position
    }

    /// Which file the position belongs to: a file replaced at the same path
    /// has another.
    pub fn incarnation(&self) -> &str {
        &self.incarnation
    }
}

/// Reasons a page passed something over ([`ThreadPage::skipped`]) that may
/// have been where background work started ([`ThreadPage::may_hide_work`]).
const LINE_CAPACITY: &str = "line_capacity";
const RECORD_UNPARSABLE: &str = "record_unparsable";
const BACKGROUND_START_UNKNOWN: &str = "background_start_unknown";

/// One page of a session's thread.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ThreadPage {
    /// The page's updates in record order.
    pub updates: Vec<acp::SessionUpdate>,
    /// Where the page begins: the cursor a forward read of it starts from.
    pub start: ThreadCursor,
    /// The page before this one, `None` at the session's start.
    pub before: Option<ThreadCursor>,
    /// Where the page's records end and the page after it begins: the
    /// cursor a forward read of what the session writes next starts from.
    pub end: ThreadCursor,
    /// Whether a forward read stopped before the session's end, with
    /// records already written past [`ThreadPage::end`].
    #[serde(default)]
    pub more: bool,
    /// The records the page passed over, by reason, such as a record past
    /// the page cap (`line_capacity`) or one whose shape the converter does
    /// not know.
    pub skipped: BTreeMap<String, usize>,
    /// The model and the effort the page's records last named as what the
    /// session runs with (each agent's converter says where: a reply, a
    /// turn's context, a model change, the prompt a turn is sent with), and
    /// for an agent that keeps them in a file beside its records, that
    /// file's (Grok's session summary); each `None` where nothing named it,
    /// and both on an older page, whose records say what the session ran
    /// with then.
    #[serde(default, skip_serializing_if = "LaunchChoice::is_default")]
    pub choice: LaunchChoice,
    /// Whether the agent's replies on the page ran with what `choice` names
    /// (`choice.rs`): a page from a reader that predates it carries none,
    /// which proves nothing.
    #[serde(default, skip_serializing_if = "Replies::is_none")]
    pub replied: Replies,
}

impl ThreadPage {
    /// Whether the page passed over a record it could not read, or a call that
    /// may leave work the records do not follow: background work may have
    /// started there that no update of the page names.
    pub fn may_hide_work(&self) -> bool {
        [LINE_CAPACITY, RECORD_UNPARSABLE, BACKGROUND_START_UNKNOWN]
            .iter()
            .any(|reason| self.skipped.contains_key(*reason))
    }
}

/// Which page of a session a read asks for.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadRead {
    /// The newest page.
    Newest,
    /// The page that ends where an earlier page began.
    Before(ThreadCursor),
    /// The records from a page's start toward the session's end, ending past
    /// [`THREAD_TAIL_BYTES`] at a record a page may begin at.
    From(ThreadCursor),
}

/// A page of the session an agent pane runs, named the way the engine reports
/// the pane's session (`agent_session.kind` and its value), as the label
/// read names it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadRequest {
    pub agent: Agent,
    /// `id` or `path`.
    pub reference_kind: String,
    pub reference_value: String,
    #[serde(default)]
    pub cwd: Option<String>,
    /// The account the pane's agent runs in, which the thread is read in;
    /// the node refuses one it did not register.
    #[serde(default, skip_serializing_if = "AccountKey::is_default")]
    pub account: AccountKey,
    pub read: ThreadRead,
}

/// How one record format is read.
#[derive(Clone, Copy)]
enum Reader {
    /// One JSON record per line.
    Lines(Lines),
    /// Cursor's content-addressed chat store.
    Cursor,
    /// Rows of one database, a message each, drawn by this.
    Rows(DrawRow),
    /// Declared unreadable; the adapter row says why. Every format has a
    /// converter now; a new format is declared here until it has one.
    #[allow(dead_code)]
    Unsupported,
}

/// Draws the message at a place of the session a path names.
type DrawRow = fn(session: &Path, place: u64, message: &Value, thread: &mut Thread);

#[derive(Clone, Copy)]
struct Lines {
    /// Picks, among the session's first records, the one that says how the
    /// others are written (Codex's history mode, Pi's checkout), so each
    /// record is read beside it.
    header: Option<fn(&Value) -> bool>,
    /// What one record adds to the thread.
    record: fn(&Value, &Session<'_>, &mut Thread),
    /// Whether a page may begin at this record: a format whose results
    /// follow their calls in order keeps a call and its results on one page.
    may_start_page: fn(&Value) -> bool,
}

/// When a line record was written: its `timestamp`, an RFC 3339 time or
/// Unix seconds or milliseconds (Grok), or agy's `created_at`.
fn record_at(record: &Value) -> Option<u64> {
    crate::timestamp_ms(record.get("timestamp").or_else(|| record.get("created_at"))).ok()
}

/// What a converter knows of the session besides the record it reads.
struct Session<'a> {
    /// The record [`Lines::header`] picked, `Value::Null` without one.
    header: &'a Value,
    /// The session file, for a format that keeps a record's attachments
    /// beside it (omp's blobs).
    path: &'a Path,
}

const fn reader(format: SessionFormat) -> Reader {
    match format {
        SessionFormat::Claude => Reader::Lines(claude::LINES),
        SessionFormat::Codex => Reader::Lines(codex::LINES),
        SessionFormat::Grok => Reader::Lines(grok::LINES),
        SessionFormat::Pi | SessionFormat::Omp => Reader::Lines(pi::LINES),
        SessionFormat::Gjc => Reader::Lines(gjc::LINES),
        SessionFormat::Antigravity => Reader::Lines(antigravity::LINES),
        SessionFormat::Cursor => Reader::Cursor,
        SessionFormat::Hermes => {
            Reader::Rows(|_, id, item, thread| hermes::record(id, item, thread))
        }
        SessionFormat::OpenCode => Reader::Rows(opencode::record),
    }
}

/// Whether sessions of `format` are read as threads.
pub const fn reads(format: SessionFormat) -> bool {
    !matches!(reader(format), Reader::Unsupported)
}

/// The page of `agent`'s session that ends at `before`, or its newest page.
///
/// A format reads `path`, which must lie in the agent's session folder
/// and, for a format that proves its owner from native records, belong to
/// `scope`. A read that cannot answer returns a named refusal, never an
/// empty page: a format declared unreadable, a missing or replaced file, a
/// stale cursor, or a page whose every conversation record failed to parse.
pub fn read_thread(
    accounts: &Accounts,
    agent: Agent,
    path: Option<&Path>,
    scope: &SessionReadScope,
    before: Option<&ThreadCursor>,
) -> Result<ThreadPage, ReadRefusal> {
    let read = match before {
        Some(cursor) => ThreadRead::Before(cursor.clone()),
        None => ThreadRead::Newest,
    };
    read_page(accounts, agent, path, scope, &read)
}

/// The page of `agent`'s session that begins at `from`, read forward: the
/// records from there toward the session's end, ending past
/// [`THREAD_TAIL_BYTES`] at a record a page may begin at, its
/// [`ThreadPage::more`] saying whether records follow its end already. A record still being
/// written is left for the next read. Refused as [`read_thread`] refuses,
/// and a page that holds no record yet is answered empty.
pub fn read_thread_from(
    accounts: &Accounts,
    agent: Agent,
    path: Option<&Path>,
    scope: &SessionReadScope,
    from: &ThreadCursor,
) -> Result<ThreadPage, ReadRefusal> {
    read_page(
        accounts,
        agent,
        path,
        scope,
        &ThreadRead::From(from.clone()),
    )
}

/// The page `request` asks for of the session an agent pane runs, located
/// and proven its native owner's as the label read proves it (an `id`
/// reference must be a plain id, a reported path must lie in the agent's
/// session folder and belong to the session it names).
pub fn read_pane_thread(
    accounts: &Accounts,
    request: &ThreadRequest,
) -> Result<ThreadPage, ReadRefusal> {
    let accounts = &accounts.reading(request.agent, &request.account)?;
    if request.reference_kind == "id"
        && !crate::label_transcript::is_session_id(&request.reference_value)
    {
        return Err("label_session_id_invalid".into());
    }
    if !reads(request.agent) {
        return Err("thread_unsupported".into());
    }
    let (path, confirmed) = crate::label_transcript::locate_confirmed(
        accounts,
        request.agent,
        &request.reference_kind,
        &request.reference_value,
        request.cwd.as_deref(),
    )?;
    let scope = SessionReadScope {
        id: match confirmed.native_session_id {
            Some(id) => id,
            None if request.reference_kind == "id" => request.reference_value.clone(),
            None => return Err("label_session_id_unconfirmed".into()),
        },
        cwd: request.cwd.clone().unwrap_or_default(),
    };
    read_page(accounts, request.agent, Some(&path), &scope, &request.read)
}

fn read_page(
    accounts: &Accounts,
    agent: Agent,
    path: Option<&Path>,
    scope: &SessionReadScope,
    read: &ThreadRead,
) -> Result<ThreadPage, ReadRefusal> {
    let mut page = read_records(accounts, agent, path, scope, read)?;
    if let Some(count) = page.skipped.remove("program_notice") {
        hide_platform::diagnostic!(serde_json::json!({
            "component": "session_thread",
            "kind": "session_thread.program_notice",
            "agent": agent.as_str(),
            "session_id": scope.id,
            "from": page.start.position,
            "count": count,
        }));
    }
    match read {
        // An older page's records say what the session ran with then.
        ThreadRead::Before(_) => {
            page.choice = LaunchChoice::default();
            page.replied = Replies::default();
        }
        ThreadRead::Newest | ThreadRead::From(_) => kept_beside(agent, path, &mut page),
    }
    Ok(page)
}

/// The choice an agent keeps outside its conversation records, which says
/// what the session runs with now, named after the page's last record:
/// Grok's session summary. One that cannot be read is counted on the page
/// as `choice_unreadable`, and the records' choice stands.
fn kept_beside(agent: Agent, path: Option<&Path>, page: &mut ThreadPage) {
    let kept = match agent {
        SessionFormat::Grok => path.map(|path| {
            crate::grok::summary(path, &mut 0).map(|summary| (summary.model, summary.effort))
        }),
        SessionFormat::Claude
        | SessionFormat::Codex
        | SessionFormat::Pi
        | SessionFormat::Omp
        | SessionFormat::Cursor
        | SessionFormat::Antigravity
        | SessionFormat::Hermes
        | SessionFormat::Gjc
        | SessionFormat::OpenCode => None,
    };
    match kept {
        None => {}
        Some(Ok((model, effort))) => {
            for (field, name) in [(Field::Model, model), (Field::Effort, effort)] {
                if let Some(name) = name {
                    choice::name_after(page, field, &name);
                }
            }
        }
        Some(Err(_)) => {
            *page
                .skipped
                .entry(choice::BESIDE_UNREADABLE.to_owned())
                .or_default() += 1
        }
    }
}

fn read_records(
    accounts: &Accounts,
    agent: Agent,
    path: Option<&Path>,
    scope: &SessionReadScope,
    read: &ThreadRead,
) -> Result<ThreadPage, ReadRefusal> {
    let ends = agent.reports_background_ends();
    match reader(agent) {
        Reader::Unsupported => Err(ReadRefusal::from("thread_unsupported")),
        Reader::Cursor => {
            let path = path.ok_or(ReadRefusal::from("thread_path_required"))?;
            crate::inside_session_root(accounts, &[agent], path)
                .map_err(|_| ReadRefusal::from("thread_outside_session_root"))?;
            crate::read_session_file(accounts, agent, path, Some(scope), || {
                cursor::read(accounts, path, scope, read, ends)
            })
            .map_err(ReadRefusal::from)
        }
        Reader::Rows(draw) => {
            let path = path.ok_or(ReadRefusal::from("thread_path_required"))?;
            crate::inside_session_root(accounts, &[agent], path)
                .map_err(|_| ReadRefusal::from("thread_outside_session_root"))?;
            crate::confirm_session_file(accounts, agent, path, Some(&scope.id), Some(&scope.cwd))
                .map_err(|error| ReadRefusal::of(&error))?;
            let crate::store::Records::Rows(rows) = crate::store::of(agent).records else {
                return Err(ReadRefusal::from("thread_unsupported"));
            };
            let thread = Thread::new(ends).at_home(accounts.home());
            read_rows(path, rows, draw, thread, read)
        }
        Reader::Lines(lines) => {
            let path = path.ok_or(ReadRefusal::from("thread_path_required"))?;
            crate::inside_session_root(accounts, &[agent], path)
                .map_err(|_| ReadRefusal::from("thread_outside_session_root"))?;
            let home = accounts.home();
            crate::read_session_file(accounts, agent, path, Some(scope), || match read {
                ThreadRead::Newest => read_lines(agent, path, home, lines, ends, None),
                ThreadRead::Before(cursor) => {
                    read_lines(agent, path, home, lines, ends, Some(cursor))
                }
                ThreadRead::From(cursor) => read_lines_from(agent, path, home, lines, ends, cursor),
            })
            .map_err(ReadRefusal::from)
        }
    }
}

/// The page `read` asks for of a session kept as rows. One read of the
/// database takes the session's row and the page's messages together, so what
/// the page says is of one moment.
fn read_rows(
    path: &Path,
    rows: crate::rows::Read,
    draw: DrawRow,
    mut thread: Thread,
    read: &ThreadRead,
) -> Result<ThreadPage, ReadRefusal> {
    use crate::rows::{Ask, Span};
    let (span, budget, given) = match read {
        ThreadRead::Newest => (Span::Before(u64::MAX), THREAD_PAGE_BYTES, None),
        ThreadRead::Before(cursor) => (
            Span::Before(cursor.position),
            THREAD_PAGE_BYTES,
            Some(cursor),
        ),
        ThreadRead::From(cursor) => (Span::From(cursor.position), THREAD_TAIL_BYTES, Some(cursor)),
    };
    let page = rows(
        path,
        &Ask {
            span,
            taken: given.map(|cursor| cursor.incarnation.as_str()),
            budget,
            limit: THREAD_PAGE_BYTES as usize,
        },
    )?;
    if page.moved {
        return Err("thread_cursor_stale".into());
    }
    let mut latest = None;
    // The message still being written is drawn as far as it goes, and drawn
    // again by the next read, which starts before it.
    for record in page.records.iter().chain(&page.open) {
        let mut at = record_at(&record.value);
        // A summary merged into a copy carries that message's time; the
        // compaction came after every message before it.
        if record.value["summary"] == true {
            at = at.max(latest);
        }
        latest = latest.max(at);
        thread.at(at);
        draw(path, record.at, &record.value, &mut thread);
    }
    if thread.nothing_readable() {
        return Err("thread_records_unreadable".into());
    }
    let cursor = |position| ThreadCursor {
        position,
        incarnation: page.held.identity.incarnation(),
    };
    let more = page.more && matches!(span, Span::From(_));
    let mut drawn = page_of(thread, cursor(page.start), cursor(page.end), more);
    // The session's row names what it runs with now.
    if !matches!(read, ThreadRead::Before(_)) {
        let now = page.held.choice;
        for (field, name) in [(Field::Model, now.model), (Field::Effort, now.effort)] {
            if let Some(name) = name {
                choice::name_after(&mut drawn, field, &name);
            }
        }
    }
    Ok(drawn)
}

/// A tool's path in the checkout's terms: a relative path is the session
/// checkout's.
fn absolute(path: &str, cwd: &str) -> String {
    if Path::new(path).is_absolute() || cwd.is_empty() {
        path.to_owned()
    } else {
        Path::new(cwd).join(path).to_string_lossy().into_owned()
    }
}

/// The session file a page reads, opened once: the page, the header and
/// the cursor's identity all come from this one descriptor.
struct Opened {
    file: SessionFile,
    incarnation: String,
    /// Whether a cursor also holds what stood before it.
    witnessed: bool,
}

impl Opened {
    /// The cursor at `position` of this file.
    fn cursor(&self, position: u64) -> Result<ThreadCursor, String> {
        let mut incarnation = self.incarnation.clone();
        if self.witnessed {
            // A file that ends before a place this read reached changed
            // under the read: its page is of no file that stands.
            let witness = Witness::at(&self.file, position)
                .map_err(|_| "thread_file_unreadable".to_owned())?
                .ok_or_else(|| "thread_cursor_stale".to_owned())?;
            incarnation = format!("{incarnation}/{}", witness.word());
        }
        Ok(ThreadCursor {
            position,
            incarnation,
        })
    }

    /// Refuses a cursor of another file, or of one whose bytes before the
    /// cursor are others now.
    fn still_holds(&self, cursor: &ThreadCursor) -> Result<(), String> {
        let stale = || "thread_cursor_stale".to_owned();
        if !self.witnessed {
            return crate::source::incarnation_continues(&cursor.incarnation, &self.incarnation)
                .then_some(())
                .ok_or_else(stale);
        }
        let witness = cursor
            .incarnation
            .strip_prefix(&self.incarnation)
            .and_then(|rest| rest.strip_prefix('/'))
            .and_then(|word| Witness::of_word(cursor.position, word))
            .ok_or_else(stale)?;
        match witness.holds(&self.file, cursor.position) {
            Ok(held) if held.same.is_some() => Ok(()),
            Ok(_) => Err(stale()),
            Err(_) => Err("thread_file_unreadable".to_owned()),
        }
    }
}

fn open(agent: Agent, path: &Path) -> Result<Opened, String> {
    let unreadable = |_| "thread_file_unreadable".to_owned();
    let file = crate::source::open(path).map_err(unreadable)?;
    let incarnation =
        crate::source::file::session_incarnation(agent, path, &file).map_err(unreadable)?;
    Ok(Opened {
        file,
        incarnation,
        witnessed: crate::store::of(agent).replaces_file,
    })
}

fn read_lines(
    agent: Agent,
    path: &Path,
    home: &Path,
    lines: Lines,
    ends: bool,
    before: Option<&ThreadCursor>,
) -> Result<ThreadPage, String> {
    let opened = open(agent, path)?;
    if let Some(cursor) = before {
        opened.still_holds(cursor)?;
    }
    let file = &opened.file;
    let page = crate::source::window::page_before(
        file,
        path,
        before.map(|cursor| cursor.position),
        THREAD_PAGE_BYTES,
    )
    .map_err(|_| "thread_file_unreadable".to_owned())?;
    let mut thread = Thread::new(ends).at_home(home);
    if page.contents.is_empty() && page.start_offset < page.end_offset {
        thread.skip(LINE_CAPACITY);
    }
    let mut records = Vec::new();
    for (at, line) in page.records() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(line) {
            Ok(record) => records.push((at, record)),
            Err(_) => thread.unreadable(RECORD_UNPARSABLE),
        }
    }
    // A page that does not start the file begins at the first record a page
    // may begin at; the records before it are read with the older page.
    let mut start = page.start_offset;
    if start > 0
        && let Some(first) = records
            .iter()
            .position(|(_, record)| (lines.may_start_page)(record))
    {
        start = records[first].0;
        records.drain(..first);
    }
    let header = header(file, lines)?;
    let session = Session {
        header: &header,
        path,
    };
    for (_, record) in &records {
        thread.at(record_at(record));
        (lines.record)(record, &session, &mut thread);
    }
    thread.end_turn();
    if thread.nothing_readable() {
        return Err("thread_records_unreadable".to_owned());
    }
    // The page before a cursor ends at that very cursor.
    let end = match before {
        Some(cursor) if cursor.position == page.end_offset => cursor.clone(),
        _ => opened.cursor(page.end_offset)?,
    };
    Ok(page_of(thread, opened.cursor(start)?, end, false))
}

/// The page a converted run of records makes.
fn page_of(thread: Thread, start: ThreadCursor, end: ThreadCursor, more: bool) -> ThreadPage {
    let (choice, replied) = thread.naming();
    let (updates, skipped) = thread.into_parts();
    ThreadPage {
        updates,
        before: (!start.at_start()).then(|| start.clone()),
        start,
        end,
        more,
        skipped: skipped
            .into_iter()
            .map(|(reason, count)| (reason.to_owned(), count))
            .collect(),
        choice,
        replied,
    }
}

/// The records from `from` toward the end of the file, read forward: the
/// page ends past [`THREAD_TAIL_BYTES`] at the next record a page may begin
/// at, or past [`THREAD_PAGE_BYTES`] wherever it is, and never takes a last
/// line that has no newline yet.
fn read_lines_from(
    agent: Agent,
    path: &Path,
    home: &Path,
    lines: Lines,
    ends: bool,
    from: &ThreadCursor,
) -> Result<ThreadPage, String> {
    let opened = open(agent, path)?;
    opened.still_holds(from)?;
    let mut file = &opened.file;
    let unreadable = |_| "thread_file_unreadable".to_owned();
    file.seek(SeekFrom::Start(from.position))
        .map_err(unreadable)?;
    let mut thread = Thread::new(ends).at_home(home);
    let mut records = Vec::new();
    let mut forward = Forward::new(file, THREAD_PAGE_BYTES as usize, from.position)
        .with_block(THREAD_BLOCK_BYTES);
    let mut after = None;
    loop {
        // Whether this page is full is decided where each record starts.
        let framer = forward.framer();
        let start = framer.settled();
        let full = start - from.position >= THREAD_TAIL_BYTES;
        if start - from.position >= THREAD_PAGE_BYTES
            && framer.pending().is_empty()
            && framer.passing_from().is_none()
        {
            after = Some(start);
            break;
        }
        match forward.next_frame().map_err(unreadable)? {
            None => break,
            Some(Frame::Over { ended, .. }) => {
                if ended {
                    thread.skip(LINE_CAPACITY);
                }
            }
            Some(Frame::Record { start, bytes }) => {
                if bytes.trim_ascii().is_empty() {
                    continue;
                }
                match serde_json::from_slice::<Value>(bytes) {
                    Ok(record) if full && (lines.may_start_page)(&record) => {
                        after = Some(start);
                        break;
                    }
                    Ok(record) => records.push(record),
                    Err(_) => thread.unreadable(RECORD_UNPARSABLE),
                }
            }
        }
    }
    let framer = forward.framer();
    // A record not written to its newline yet is read with the next page.
    let end = after.unwrap_or(framer.passing_from().unwrap_or(framer.settled()));
    let header = header(file, lines)?;
    let session = Session {
        header: &header,
        path,
    };
    for record in &records {
        thread.at(record_at(record));
        (lines.record)(record, &session, &mut thread);
    }
    thread.end_turn();
    if thread.nothing_readable() {
        return Err("thread_records_unreadable".to_owned());
    }
    let end = opened.cursor(end)?;
    Ok(page_of(thread, from.clone(), end, after.is_some()))
}

/// The first of the session's first [`HEADER_RECORDS`] records that the
/// format's header picks chooses, read on its own whatever page is asked
/// for; `Value::Null` for a format with none.
fn header(file: &SessionFile, lines: Lines) -> Result<Value, String> {
    let Some(picks) = lines.header else {
        return Ok(Value::Null);
    };
    let head = file
        .head()
        .map_err(|_| "thread_file_unreadable".to_owned())?;
    match crate::source::facts::naming_record(head, HEADER_RECORDS, picks) {
        Ok(Some(record)) => Ok(record),
        Ok(None) | Err(_) => Err("thread_header_unreadable".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::window::meanwhile;

    /// A page in either direction asks its cursor of the file before it
    /// reads. A file cut after its length was looked at refuses the cursor as
    /// stale, as one found shorter does, so the thread is read anew; and a
    /// page whose own end the file no longer reaches is of no file that
    /// stands.
    #[test]
    fn a_file_cut_under_a_page_read_refuses_its_cursor_as_stale() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("session.jsonl");
        let header = "{\"type\":\"session\",\"version\":5,\"id\":\"s\",\"cwd\":\"/r\"}\n";
        let said = |text: &str| {
            format!(
                "{{\"type\":\"message\",\"id\":\"a\",\"parentId\":null,\
                 \"timestamp\":\"2026-10-03T01:03:00.000Z\",\"message\":{{\"role\":\"user\",\
                 \"content\":[{{\"type\":\"text\",\"text\":\"{text}\"}}],\"attribution\":\"user\"}}}}\n"
            )
        };
        let shorter = format!("{header}{}", said("first words"));
        let text = format!("{shorter}{}", said("second words"));
        let page = |read: Option<(&ThreadCursor, bool)>| match read {
            Some((from, true)) => {
                read_lines_from(Agent::Gjc, &path, root.path(), gjc::LINES, false, from)
            }
            Some((before, false)) => read_lines(
                Agent::Gjc,
                &path,
                root.path(),
                gjc::LINES,
                false,
                Some(before),
            ),
            None => read_lines(Agent::Gjc, &path, root.path(), gjc::LINES, false, None),
        };
        let cut = || {
            let (at, shorter) = (path.clone(), shorter.clone());
            meanwhile::before_the_next_read(move || std::fs::write(at, shorter).unwrap());
        };
        std::fs::write(&path, &text).unwrap();
        let drawn = page(None).unwrap();
        for newer in [true, false] {
            std::fs::write(&path, &text).unwrap();
            assert!(page(Some((&drawn.end, newer))).is_ok(), "newer {newer}");
            cut();
            assert_eq!(
                page(Some((&drawn.end, newer))).unwrap_err(),
                "thread_cursor_stale",
                "newer {newer}"
            );
            let left = page(None).unwrap();
            let words = format!("{:?}", left.updates);
            assert!(words.contains("first words") && !words.contains("second words"));
        }
        // The newest page's own end is a place too.
        std::fs::write(&path, &text).unwrap();
        cut();
        assert_eq!(page(None).unwrap_err(), "thread_cursor_stale");
        assert!(page(None).is_ok());
    }
}

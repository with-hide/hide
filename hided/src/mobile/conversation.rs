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

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

use hide_agent_adapter::AccountKey;
use hide_core::engine::{EngineHandle, PaneSessionKind};
use hide_session::thread::{HideCall, ThreadCursor, ThreadRead, ThreadRequest, read_pane_thread};
use hide_session::{Accounts, Agent, SessionIdentity};
use serde_json::{Map, Value, json};

use super::pane::PaneError;

/// The messages one page carries at most: the operator's and the agent's.
pub const PAGE_MESSAGES: usize = 30;
/// The updates one page carries at most, the work between its messages
/// included.
const PAGE_UPDATES: usize = 600;
/// The words one page carries at most, past its newest message.
const PAGE_TEXT_BYTES: usize = 256 * 1024;
/// The thread pages one page or one catch-up reads at most; a longer
/// catch-up starts over from the newest page.
const READS_PER_PAGE: usize = 8;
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
}

/// One update of the thread as it was read, by the name the phone keeps it
/// under: ids grow with what is appended and shrink with each older page,
/// so they stay in order whatever page brought them.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: u64,
    update: Value,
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
}

impl Source {
    /// The thread of this session, read in `account`.
    pub fn thread_request(&self, account: AccountKey) -> ThreadRequest {
        let (reference_kind, reference_value) = match &self.identity {
            SessionIdentity::Id(id) => ("id", id.clone()),
            SessionIdentity::Path(path) => ("path", path.to_string_lossy().into_owned()),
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
        .and_then(|agent| agent.format().adapter().conversation)
        .filter(|format| hide_session::thread::reads(*format))
        .map(Agent::from_format)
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
    fn read(&self, read: ThreadRead) -> Result<hide_session::thread::ThreadPage, ReadError> {
        let request = ThreadRequest {
            read,
            ..self.request.clone()
        };
        read_pane_thread(&self.accounts, &request).map_err(refused)
    }
}

/// What waits for the phone's pull: the older updates of the last thread
/// page read, and the thread page before them.
#[derive(Debug, Default)]
struct Older {
    held: Vec<Value>,
    before: Option<ThreadCursor>,
    /// The id the next older entry takes.
    next_id: u64,
    /// The id of the oldest entry the phone was sent, the cursor its pull
    /// names.
    oldest: Option<u64>,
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

/// Where a full page starts in `updates` (oldest first), or `None` while they
/// do not fill one: [`PAGE_MESSAGES`] messages, [`PAGE_UPDATES`] updates, or
/// [`PAGE_TEXT_BYTES`] of words past the newest message.
fn page_start(updates: &[Value]) -> Option<usize> {
    let mut messages = 0;
    let mut text = 0;
    for (taken, update) in updates.iter().rev().enumerate() {
        let words = message_key(update)
            .map(|_| update["content"]["text"].as_str().map_or(0, str::len))
            .unwrap_or(0);
        let is_message = message_key(update).is_some();
        if taken == PAGE_UPDATES
            || (is_message && messages == PAGE_MESSAGES)
            || (messages > 0 && text + words > PAGE_TEXT_BYTES)
        {
            return Some(updates.len() - taken);
        }
        messages += usize::from(is_message);
        text += words;
    }
    None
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
        let accounts = accounts.reading(source.agent, account).map_err(refused)?;
        let reader = Reader {
            accounts,
            request: source.thread_request(account.clone()),
        };
        let newest = reader.read(ThreadRead::Newest)?;
        let end = newest.end.clone();
        let read = updates_of(&newest);
        let (live_start, newest_len) = (newest.start.clone(), read.len());
        let older = Arc::new(Mutex::new(Older {
            held: read,
            before: newest.before.clone(),
            next_id: FIRST_ID - 1,
            oldest: None,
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
            },
            next_id: FIRST_ID,
            newest: None,
            older,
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
        Ok((open, page))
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
        }
    }

    /// What changed since the last read.
    pub fn poll(&mut self) -> Result<Tail, ReadError> {
        match self.form {
            Form::Messages => self.poll_on(),
            Form::Thread => self.poll_live(),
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
        if probe.updates.is_empty() && !probe.more {
            self.end = probe.end;
            return Ok(Tail::Entries(Page::default()));
        }
        let mut entries = Vec::new();
        let mut parts = BTreeMap::new();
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
            let found = hide_core::thread_page_parts(&fresh, &parts);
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
            if !page.more {
                self.end = page.end;
                return Ok(Tail::Entries(Page {
                    entries,
                    before: None,
                    parts,
                    drop_from,
                }));
            }
            // The live page filled: the phone holds it whole, and the next
            // one starts where it ended.
            self.live = Live {
                start: page.end,
                held: 0,
                sent: Vec::new(),
            };
        }
        Ok(Tail::Reset)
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
        // Still behind after every read: the newest page instead.
        if behind {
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
            before: None,
            parts,
            drop_from: None,
        }))
    }
}

/// Reads older pages of one conversation.
#[derive(Clone, Debug)]
pub struct Pager {
    reader: Reader,
    older: Arc<Mutex<Older>>,
}

impl Pager {
    /// The page before `cursor`, the id of the oldest entry the phone holds;
    /// a cursor other than the one this conversation last gave is refused.
    pub fn before(&self, cursor: u64) -> Result<Page, ReadError> {
        self.page(Some(cursor))
    }

    fn page(&self, cursor: Option<u64>) -> Result<Page, ReadError> {
        let mut older = self
            .older
            .lock()
            .map_err(|_| ReadError::Refused("conversation_poisoned".to_owned()))?;
        if cursor.is_some() && cursor != older.oldest {
            return Err(ReadError::Refused("conversation_cursor_stale".to_owned()));
        }
        let mut reads = 0;
        let start = loop {
            if let Some(start) = page_start(&older.held) {
                break start;
            }
            let Some(before) = older.before.clone().filter(|_| reads < READS_PER_PAGE) else {
                break 0;
            };
            let page = self.reader.read(ThreadRead::Before(before))?;
            reads += 1;
            let mut read = updates_of(&page);
            read.append(&mut older.held);
            older.held = read;
            older.before = page.before;
        };
        let taken = older.held.split_off(start);
        let parts = hide_core::thread_page_parts(&taken, &BTreeMap::new());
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
        Ok(Page {
            before: older.oldest,
            entries,
            parts,
            drop_from: None,
        })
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

/// A call's input with every word a token and nothing else: its keys stay,
/// so the phone's rule finds the word that names what the call worked on.
fn tokened_input(value: &Value, depth: usize, budget: &mut Budget) -> Option<Value> {
    match value {
        Value::String(text) => budget.take(1).then(|| Value::String(token(text))),
        Value::Array(items) if depth < INPUT_DEPTH => Some(Value::Array(
            items
                .iter()
                .take(INPUT_ITEMS)
                .filter_map(|item| tokened_input(item, depth + 1, budget))
                .collect(),
        )),
        Value::Object(fields) if depth < INPUT_DEPTH => Some(Value::Object(
            fields
                .iter()
                .take(INPUT_ITEMS)
                .filter_map(|(key, item)| {
                    tokened_input(item, depth + 1, budget).map(|item| (key.clone(), item))
                })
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

/// The marks of a call the phone draws by: when it ran, its question and
/// its answers.
fn call_meta(update: &Value) -> Option<Value> {
    let hide = &update["_meta"]["hide"];
    let kept = ["at_ms", "question", "answers"]
        .into_iter()
        .filter(|key| !hide[*key].is_null())
        .map(|key| (key.to_owned(), hide[key].clone()))
        .collect::<Map<_, _>>();
    (!kept.is_empty()).then(|| json!({"hide": kept}))
}

/// A tool call or its update as the phone is sent it: its id, kind, state,
/// marks, and its input, places and changes as tokens; never its title, its
/// output or an image it made. A call that made a Hide part keeps no input,
/// since its part says what it did.
fn redact_call(update: &Value, part: bool) -> Value {
    let mut out = Map::new();
    for key in ["sessionUpdate", "toolCallId", "kind", "status"] {
        if !update[key].is_null() {
            out.insert(key.to_owned(), update[key].clone());
        }
    }
    if update["sessionUpdate"] == "tool_call" {
        out.insert("title".to_owned(), json!(""));
    }
    if let Some(meta) = call_meta(update) {
        out.insert("_meta".to_owned(), meta);
    }
    if part {
        return Value::Object(out);
    }
    let mut budget = Budget(0);
    let mut cut = false;
    if let Some(input) = update.get("rawInput") {
        match tokened_input(input, 0, &mut budget) {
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
            let meta = out.entry("_meta").or_insert_with(|| json!({"hide": {}}));
            meta["hide"]["truncated"] = json!(true);
        }
        out.insert("content".to_owned(), Value::Array(diffs));
    }
    Value::Object(out)
}

/// A message's piece as the phone is sent it: words as written, cut words
/// marked `…`, an image by its type alone, a file by its name alone.
fn redact_block(block: &Value) -> Option<Value> {
    match block["type"].as_str()? {
        "text" => {
            let mut text = block["text"].as_str()?.to_owned();
            if block["_meta"]["hide"]["truncated"] == true {
                text.push('…');
            }
            Some(json!({"type": "text", "text": text}))
        }
        "image" => Some(json!({"type": "image", "mimeType": block["mimeType"], "data": ""})),
        "resource_link" => Some(
            json!({"type": "resource_link", "name": block["name"], "uri": "", "mimeType": block["mimeType"]}),
        ),
        _ => None,
    }
}

/// An update as a phone that reads the thread is sent it; `None` for one it
/// has no use for.
fn redact(update: &Value, parts: &BTreeMap<String, HideCall>) -> Option<Value> {
    match update["sessionUpdate"].as_str()? {
        kind @ ("user_message_chunk" | "agent_message_chunk") => {
            let mut out =
                json!({"sessionUpdate": kind, "content": redact_block(&update["content"])?});
            if let Some(message) = update["messageId"].as_str() {
                out["messageId"] = json!(message);
            }
            let hide = &update["_meta"]["hide"];
            let kept = ["origin", "from", "kind", "summary", "at_ms"]
                .into_iter()
                .filter(|key| !hide[*key].is_null())
                .map(|key| (key.to_owned(), hide[key].clone()))
                .collect::<Map<_, _>>();
            if !kept.is_empty() {
                out["_meta"] = json!({"hide": kept});
            }
            Some(out)
        }
        // A thought is counted in its run, never read on the phone.
        "agent_thought_chunk" => Some(json!({
            "sessionUpdate": "agent_thought_chunk", "messageId": update["messageId"],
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
    value
}

/// The names `parts` and the updates' letters name, for placing.
pub fn named_sessions(page: &Page) -> (Vec<Value>, BTreeMap<String, HideCall>) {
    let updates = page
        .entries
        .iter()
        .map(|entry| entry.update.clone())
        .collect::<Vec<_>>();
    let parts = page
        .parts
        .iter()
        .filter(|(_, part)| matches!(part, HideCall::Letter { .. } | HideCall::Spawn { .. }))
        .take(SESSIONS)
        .map(|(id, part)| (id.clone(), part.clone()))
        .collect();
    let letters = updates
        .into_iter()
        .filter(|update| update["_meta"]["hide"]["from"].is_string())
        .take(SESSIONS)
        .map(|update| json!({"_meta": {"hide": {"from": update["_meta"]["hide"]["from"]}}}))
        .collect();
    (letters, parts)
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
        Form::Thread => {
            let updates = page
                .entries
                .iter()
                .filter_map(|entry| {
                    redact(&entry.update, &page.parts)
                        .map(|update| json!({"id": entry.id, "update": update}))
                })
                .collect::<Vec<_>>();
            let parts = page
                .parts
                .iter()
                .map(|(id, part)| (id.clone(), redact_part(part)))
                .collect::<Map<_, _>>();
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
        let Some(key) = message_key(&entry.update) else {
            continue;
        };
        let block = &entry.update["content"];
        let text = block["text"].as_str().unwrap_or_default();
        let truncated = block["_meta"]["hide"]["truncated"] == true;
        let (images, file) = match block["type"].as_str() {
            Some("image") => (1, None),
            Some("resource_link") => (0, block["name"].as_str().map(str::to_owned)),
            _ => (0, None),
        };
        let who = match (key.kind.as_str(), key.origin.as_deref()) {
            ("agent_message_chunk", _) => "agent",
            (_, Some("interrupted")) => "stopped",
            _ => "you",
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
    use std::path::PathBuf;

    const ID: &str = "b92ea92e-9a98-4f83-b0cd-566cf1cdc37a";
    /// The thread sample's checkout, replaced by the real folder.
    const CHECKOUT: &str = "/work/app";

    /// A Claude Code session in a home of its own, read by its path.
    struct Session {
        _home: tempfile::TempDir,
        home: PathBuf,
        cwd: PathBuf,
        path: PathBuf,
    }

    impl Session {
        fn new(lines: &[String]) -> Self {
            let home = tempfile::tempdir().unwrap();
            let root = home.path().canonicalize().unwrap();
            let cwd = root.join("app");
            std::fs::create_dir(&cwd).unwrap();
            let path = root.join(format!(".claude/projects/-work-app/{ID}.jsonl"));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let session = Self {
                _home: home,
                home: root,
                cwd,
                path,
            };
            std::fs::write(&session.path, "").unwrap();
            session.append(lines);
            session
        }

        /// The real session the thread reader's contract reads.
        fn sample() -> Self {
            let session = Self::new(&[]);
            let text = include_str!(
                "../../../hide-session/tests/fixtures/thread/claude-2.1.314/projects/-work-app/b92ea92e-9a98-4f83-b0cd-566cf1cdc37a.jsonl"
            );
            let native = serde_json::to_string(session.cwd.to_str().unwrap()).unwrap();
            std::fs::write(
                &session.path,
                text.replace(CHECKOUT, &native[1..native.len() - 1]),
            )
            .unwrap();
            session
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
                agent: Agent::Claude,
                identity: SessionIdentity::path(self.path.clone()),
                cwd: Some(self.cwd.to_str().unwrap().to_owned()),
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

    /// Every word a tool call holds that names a place or carries what ran,
    /// what came out or what changed: its title, its input's strings, its
    /// output, its content's words and changed lines, and its places.
    fn tool_words(update: &Value, found: &mut Vec<String>) {
        fn strings(value: &Value, found: &mut Vec<String>) {
            match value {
                Value::String(text) => {
                    found.push(text.clone());
                    found.extend(text.lines().map(str::to_owned));
                }
                Value::Array(items) => items.iter().for_each(|item| strings(item, found)),
                Value::Object(fields) => fields.values().for_each(|item| strings(item, found)),
                _ => {}
            }
        }
        for key in ["title", "rawInput", "rawOutput", "content", "locations"] {
            if let Some(value) = update.get(key) {
                strings(value, found);
            }
        }
    }

    /// c2: the frame a phone that reads the thread is sent from a real
    /// session carries no piece of a command, a path, a diff or an output:
    /// a tool call leaves as its kind, its state, when it ran and tokens,
    /// while every change keeps its count of lines.
    #[test]
    fn commands_paths_diffs_and_output_never_leave_for_the_phone() {
        let session = Session::sample();
        let (_, page) = session.open(Form::Thread);
        let mut secret = Vec::new();
        for entry in &page.entries {
            if message_key(&entry.update).is_none() {
                tool_words(&entry.update, &mut secret);
            }
        }
        secret.push(session.cwd.to_str().unwrap().to_owned());
        secret.retain(|word| {
            word.trim().chars().count() >= 4
                && !matches!(word.as_str(), "text" | "diff" | "content")
        });
        secret.sort();
        secret.dedup();
        assert!(
            secret.iter().any(|word| word.contains("login.html")),
            "the sample changed files"
        );
        let fields = fields_of_thread(&page);
        let updates = fields["updates"].as_array().unwrap();
        let calls = updates
            .iter()
            .map(|item| &item["update"])
            .filter(|update| update["toolCallId"].is_string())
            .collect::<Vec<_>>();
        assert!(!calls.is_empty());
        let sent = serde_json::to_string(&(&calls, &fields["parts"])).unwrap();
        for word in &secret {
            assert!(!sent.contains(word.as_str()), "{word:?} left for the phone");
        }
        for call in &calls {
            assert_eq!(call.get("rawOutput"), None);
            if call["sessionUpdate"] == "tool_call" {
                assert_eq!(call["title"], "");
                assert!(call["kind"].is_string());
            }
        }
        // A change keeps its lines' count and their equality, so the phone
        // counts it as the desktop does.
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
        assert_eq!(raw.len(), tokened.len());
        for (raw, tokened) in raw.iter().zip(&tokened) {
            let lines = |value: &Value| value.as_str().map(|text| text.split('\n').count());
            assert_eq!(lines(&raw["newText"]), lines(&tokened["newText"]));
            assert_eq!(lines(&raw["oldText"]), lines(&tokened["oldText"]));
        }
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
}

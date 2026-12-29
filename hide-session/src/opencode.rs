//! OpenCode's sessions, read from its one SQLite database.
//!
//! OpenCode 2 keeps every session of an account in `opencode.db`: a
//! `session_v2` row names the session's folder, title and model, and its
//! `session_message` rows are the conversation in the order of their `seq`. A
//! row is read as one record whose place is that number (`crate::rows`),
//! unique in its session and never used again. OpenCode only adds messages,
//! and an `/undo` takes the last ones away once the next prompt commits it, so
//! a place still stands while the message beside it does.
//!
//! What an assistant's message says, thinks and calls are its items, which the
//! record holds in one of two forms, read alike in OpenCode's own order
//! (`SessionHistory.withParts`): rows of `session_part` first, then what stands
//! in the message itself. 2.6.7 writes rows; 2.1.0 wrote them into the
//! message, and so did the 2.x that moved a conversation of OpenCode 1 into
//! these tables. OpenCode 1's own tables (`session`, `message`, `part`)
//! stay in the file beside them, never written again, and are not read: a
//! database that holds those alone is refused as [`ONE_ONLY`], and a listing
//! finds no session in it.
//!
//! A message is one step of the agent, tool calls and their results included,
//! written into as the step goes on. The one still being written is the page's
//! `open` record: the read ends before it, and a question waits in it. A
//! prompt sent while a step is under way waits in OpenCode's inbox and becomes
//! a message once the step is whole, whether the step was saying or calling;
//! only a command the person ran themselves is written beside it (measured on
//! 2.6.7, 2026-12-28).
//!
//! The database's shape is told by the columns a read needs, never by its
//! list of migrations, of which three months brought 35: one without a column
//! is refused as [`SCHEMA_UNKNOWN`]. Read on 2.1.0 and 2.6.7 (2026-12-28).

use std::path::{Path, PathBuf};

use hide_agent_adapter::LaunchChoice;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value, json};

use crate::catalog::Catalog;
use crate::links::Links;
use crate::rows::{self, Ask, Facts, Held, Listed, Page, Record, Span, split};
use crate::session_activity::SessionActivity;
use crate::source::FileIdentity;
use crate::store::{Records, Store};
use crate::turns::{ToolTurnMark, TurnMark};
use crate::usage::{Counted, CountedRows};
use crate::{
    Agent, ConfirmedLabelSession, ConversationEvent, EventKind, GithubSightings, LineResult,
    ReadRefusal, SkipReason,
};

/// Why a database whose tables lack a column these reads need is refused.
pub const SCHEMA_UNKNOWN: &str = "opencode_db_schema_unknown";
/// Why a database only OpenCode 1 wrote is refused.
pub const ONE_ONLY: &str = "opencode_db_version_1";

const REASONS: crate::sqlite::Reasons = crate::sqlite::Reasons {
    busy: "opencode_db_busy",
    unreadable: "opencode_db_unreadable",
    changed: "opencode_db_changed",
    work: "opencode_db_work_capacity",
};

pub(crate) static STORE: Store = Store {
    below_home: None,
    checked_path: rows::checked_path,
    locate: |accounts, identity, cwd, _| {
        rows::locate(accounts, Agent::OpenCode, identity, cwd, newest_in)
    },
    proof: |_, path, reported_id, cwd| proof(path, reported_id, cwd),
    header: Some(|_, path| rows::header(path, facts)),
    // `opencode --session <id>` opens the session its database keeps under
    // that id whichever folder it is started in, and makes a new one under an
    // id it does not keep, so the session's own row is the route's proof.
    route: Some(|_, path, id, cwd| proof(path, Some(id), cwd.to_str()).map(drop)),
    // The proof and the look are each one read of the session's own row, so
    // nothing between them can put another session in its place.
    activity: |_, _, path, before| Ok((activity(path)?, before.incarnation)),
    account: |accounts, agent, id| rows::account(accounts, agent, id, keeps),
    records: Records::Rows(page),
    catalog: Catalog::Folders(|root, since| {
        listed_in(&root.place, since, u64::MAX, crate::sqlite::SEARCH_ROWS)
            .map(rows::worked)
            .map_err(String::from)
    }),
    links: Links::Rows(|database, since, until, limit| {
        listed_in(database, since, until, limit).map(|found| rows::changed(database, found))
    }),
    usage: Some(Counted::Rows(CountedRows {
        list: crate::usage::opencode::list,
        read: crate::usage::opencode::read,
    })),
    title: |_, _, _, parsed| parsed.title.clone(),
    unread_forms: &[SCHEMA_UNKNOWN, ONE_ONLY],
    replaces_file: false,
    standing: None,
    subagents: None,
};

/// SQLite's work in one read, past what a page of the smallest rows takes.
const SQL_STEPS: usize = 8_000_000;
/// A row's cost to a read's budget beside its text.
const ROW_OVERHEAD_BYTES: u64 = 64;
/// The longest title, folder and model a session row may name to be read.
const NAME_LIMIT_BYTES: i64 = 4 * 1024;
/// The longest row SQLite looks into for the parts of it that fit a record.
pub(crate) const SCAN_LIMIT_BYTES: i64 = 8 * 1024 * 1024;
/// The most bytes of items one message is read with, whatever is left of the
/// read's budget: a message is read once, so what is left out stays out.
const ITEMS_LIMIT_BYTES: u64 = 4 * 1024 * 1024;

/// The conversations a listing looks at, the last touched first: an account
/// keeps every one it ever had, so an older one is left out of a listing rather
/// than the listing refused, and a read that names it answers.
const LISTED_ROWS: i64 = 4096;

const SESSION_COLUMNS: &[&str] = &[
    "id",
    "parent_id",
    "directory",
    "title",
    "model",
    "time_created",
    "time_updated",
];
const MESSAGE_COLUMNS: &[&str] = &[
    "id",
    "session_id",
    "type",
    "seq",
    "time_created",
    "time_updated",
    "data",
];
const PART_COLUMNS: &[&str] = &["message_id", "ordinal", "time_updated", "data"];

/// How the database holds an assistant's items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    /// As rows of `session_part`, and in the message where one was never split.
    Parts,
    /// In the message alone (2.1.0).
    Inline,
}

impl Form {
    /// The form `connection`'s database has, or why it is not read.
    fn of(connection: &Connection) -> rusqlite::Result<Result<Self, &'static str>> {
        let mut columns = connection.prepare("SELECT name FROM pragma_table_info(?1)")?;
        let mut held = |table: &str| {
            columns
                .query_map([table], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()
        };
        let has = |held: &[String], needed: &[&str]| {
            needed
                .iter()
                .all(|column| held.iter().any(|name| name == column))
        };
        let sessions = held("session_v2")?;
        if sessions.is_empty() && !held("message")?.is_empty() && !held("part")?.is_empty() {
            return Ok(Err(ONE_ONLY));
        }
        let parts = held("session_part")?;
        Ok(
            if !has(&sessions, SESSION_COLUMNS) || !has(&held("session_message")?, MESSAGE_COLUMNS)
            {
                Err(SCHEMA_UNKNOWN)
            } else if parts.is_empty() {
                Ok(Self::Inline)
            } else if has(&parts, PART_COLUMNS) {
                Ok(Self::Parts)
            } else {
                Err(SCHEMA_UNKNOWN)
            },
        )
    }

    /// When the session whose row the query names `s` was last written to, its
    /// newest items among what is asked: OpenCode writes one without touching
    /// its message.
    fn written(self) -> String {
        match self {
            Self::Parts => format!(
                "max({WRITTEN}, coalesce((SELECT max(time_updated) FROM session_part \
                 WHERE message_id IN (SELECT id FROM session_message \
                 WHERE session_id = s.id ORDER BY seq DESC LIMIT 4)), 0))"
            ),
            Self::Inline => WRITTEN.to_owned(),
        }
    }
}

/// When a message of the session `s` was last written, else when it began. The
/// first of several rows OpenCode adds at a step's end may still be written
/// into, never an older one.
const WRITTEN: &str = "coalesce((SELECT max(time_updated) FROM \
     (SELECT time_updated FROM session_message WHERE session_id = s.id \
      ORDER BY seq DESC LIMIT 4)), s.time_created)";

/// The place after a session's newest message, 0 with none; the session's row
/// is `s` in the query.
const REACH: &str = "coalesce((SELECT max(seq) + 1 FROM session_message \
     WHERE session_id = s.id), 0)";

/// `column` of the session row `s` where it is a text that fits a name.
fn name(column: &str) -> String {
    format!(
        "CASE WHEN typeof(s.{column}) = 'text' AND octet_length(s.{column}) <= {NAME_LIMIT_BYTES} \
         THEN s.{column} END"
    )
}

/// One read of `database`, handed the form it holds an assistant's items in.
pub(crate) fn with_read<T>(
    database: &Path,
    read: impl FnOnce(&Connection, Form) -> rusqlite::Result<T>,
) -> Result<T, ReadRefusal> {
    let folder = database
        .parent()
        .ok_or_else(|| ReadRefusal::from(REASONS.unreadable))?;
    crate::sqlite::with_read(
        folder,
        Path::new(""),
        database,
        &REASONS,
        SQL_STEPS,
        |connection| match Form::of(connection)? {
            Ok(form) => read(connection, form).map(Ok),
            Err(reason) => Ok(Err(reason)),
        },
    )?
    .map_err(|error: rusqlite::Error| crate::sqlite::refusal(&REASONS, &error))?
    .map_err(ReadRefusal::from)
}

/// [`with_read`] for a listing, which finds nothing where no database is and
/// nothing in one only OpenCode 1 wrote.
pub(crate) fn listing<T>(
    database: &Path,
    read: impl FnOnce(&Connection, Form) -> rusqlite::Result<Vec<T>>,
) -> Result<Vec<T>, ReadRefusal> {
    if crate::sqlite::absent(database) {
        return Ok(Vec::new());
    }
    match with_read(database, read) {
        Err(refusal) if refusal.reason() == ONE_ONLY => Ok(Vec::new()),
        answer => answer,
    }
}

/// What a session's own row says of it, and how far its messages reach.
struct Session {
    cwd: Option<String>,
    title: String,
    choice: LaunchChoice,
    child: bool,
    created_ms: u64,
    reach: u64,
    written_ms: u64,
}

impl Session {
    /// Set once, and other for a session made anew under an id.
    fn identity(&self) -> FileIdentity {
        FileIdentity {
            first: self.created_ms,
            second: 0,
            high: 0,
        }
    }
}

fn count(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

/// The model of a session or a message as `opencode` takes it, and the effort
/// it runs at: OpenCode's `variant`, whose `default` is none chosen.
pub(crate) fn choice(model: &Value) -> LaunchChoice {
    let named = |key: &str| model[key].as_str().filter(|name| !name.is_empty());
    LaunchChoice {
        model: named("id").map(|id| match named("providerID") {
            Some(provider) => format!("{provider}/{id}"),
            None => id.to_owned(),
        }),
        effort: named("variant")
            .filter(|variant| *variant != "default")
            .map(str::to_owned),
    }
}

/// The title OpenCode 1 gave a conversation until it was named, which one it
/// left unnamed still carries; OpenCode 2 gives none.
fn unnamed(title: &str) -> bool {
    title
        .strip_prefix("New session - ")
        .is_some_and(|at| crate::parse_rfc3339(at).is_some())
}

fn session(connection: &Connection, form: Form, id: &str) -> rusqlite::Result<Option<Session>> {
    connection
        .query_row(
            &format!(
                "SELECT {directory}, {title}, {model}, s.parent_id IS NOT NULL, s.time_created, \
                 {REACH}, {written} FROM session_v2 s WHERE s.id = ?1",
                directory = name("directory"),
                title = name("title"),
                model = name("model"),
                written = form.written(),
            ),
            [id],
            |row| {
                Ok(Session {
                    cwd: row
                        .get::<_, Option<String>>(0)?
                        .filter(|cwd| !cwd.trim().is_empty()),
                    title: row
                        .get::<_, Option<String>>(1)?
                        .filter(|title| !unnamed(title))
                        .unwrap_or_default(),
                    choice: row
                        .get::<_, Option<String>>(2)?
                        .and_then(|model| serde_json::from_str(&model).ok())
                        .map(|model: Value| choice(&model))
                        .unwrap_or_default(),
                    child: row.get(3)?,
                    created_ms: count(row.get(4)?),
                    reach: count(row.get(5)?),
                    written_ms: count(row.get(6)?),
                })
            },
        )
        .optional()
}

/// The session `path` names, refused when the database holds none or a
/// subagent runs it.
fn root_session(
    connection: &Connection,
    form: Form,
    id: &str,
) -> rusqlite::Result<Result<Session, &'static str>> {
    Ok(match session(connection, form, id)? {
        None => Err("session_file_missing"),
        Some(session) if session.child => Err("label_session_not_root"),
        Some(session) => Ok(session),
    })
}

fn read_session(path: &Path) -> Result<Session, ReadRefusal> {
    let (database, id) = split(path).ok_or("label_session_id_invalid")?;
    Ok(with_read(database, |connection, form| {
        root_session(connection, form, id)
    })??)
}

/// Proves that `path` names a session of the operator's (`rows::prove`):
/// OpenCode opens a conversation from any folder, so the id a pane reports
/// proves it alone.
fn proof(
    path: &Path,
    reported_id: Option<&str>,
    cwd: Option<&str>,
) -> anyhow::Result<ConfirmedLabelSession> {
    rows::prove(Agent::OpenCode, path, reported_id, cwd, facts)
}

fn facts(path: &Path) -> Result<Facts, ReadRefusal> {
    let session = read_session(path)?;
    Ok(Facts {
        identity: session.identity(),
        reach: session.reach,
        started_ms: session.created_ms,
        cwd: session.cwd,
    })
}

/// A session as a listing finds it.
pub(crate) struct Found {
    pub(crate) id: String,
    cwd: Option<String>,
    pub(crate) written_ms: u64,
    pub(crate) reach: u64,
}

/// The sessions in `database` a message of which was written from `since` to
/// `until`, in milliseconds, newest first and at most `limit`, of the `looked`
/// last touched ones; a subagent's among them for a reader of `every` one.
pub(crate) fn newest(
    database: &Path,
    every: bool,
    (since, until): (u64, u64),
    looked: i64,
    limit: i64,
) -> Result<Vec<Found>, ReadRefusal> {
    let bound = |time: u64| i64::try_from(time).unwrap_or(i64::MAX);
    listing(database, |connection, _| {
        connection
            .prepare(&format!(
                "WITH looked AS MATERIALIZED (SELECT s.id, {directory}, {WRITTEN} AS written, \
                 {REACH} FROM (SELECT id, directory, time_created FROM session_v2 \
                 WHERE ?1 OR parent_id IS NULL ORDER BY time_updated DESC, id LIMIT ?2) s) \
                 SELECT * FROM looked WHERE written BETWEEN ?3 AND ?4 \
                 ORDER BY written DESC, id LIMIT ?5",
                directory = name("directory"),
            ))?
            .query_map(
                params![every, looked, bound(since), bound(until), limit],
                |row| {
                    Ok(Found {
                        id: row.get(0)?,
                        cwd: row.get(1)?,
                        written_ms: count(row.get(2)?),
                        reach: count(row.get(3)?),
                    })
                },
            )?
            .collect()
    })
}

/// The operator's sessions in `database` as every listing but the usage's names
/// them.
fn listed_in(
    database: &Path,
    since: u64,
    until: u64,
    limit: i64,
) -> Result<Vec<Listed>, ReadRefusal> {
    let found = newest(database, false, (since, until), LISTED_ROWS, limit)?;
    Ok(found
        .into_iter()
        .map(|session| Listed {
            stamp: format!("{}:{}", session.reach, session.written_ms),
            id: session.id,
            cwd: session.cwd,
            written_ms: session.written_ms,
        })
        .collect())
}

fn newest_in(database: &Path, cwd: &str) -> Result<Option<String>, ReadRefusal> {
    rows::newest_in(cwd, || {
        listed_in(database, 0, u64::MAX, crate::sqlite::SEARCH_ROWS)
    })
}

/// Whether the account's database keeps session `id`.
fn keeps(database: &Path, id: &str) -> Result<bool, ReadRefusal> {
    let found = listing(database, |connection, _| {
        connection
            .prepare("SELECT 1 FROM session_v2 WHERE id = ?1")?
            .query_map([id], |_| Ok(()))?
            .collect()
    })?;
    Ok(!found.is_empty())
}

/// How far the session reaches and when it was last written. An item written
/// into the message under way moves the time alone, so both say it.
fn activity(path: &Path) -> Result<SessionActivity, ReadRefusal> {
    let session = read_session(path)?;
    let mark = session.reach + session.written_ms;
    Ok(SessionActivity {
        modified_at_unix_ms: session.written_ms,
        bytes: mark,
        write_mark: Some(mark),
    })
}

/// The messages of the session `path` names that `ask` asks for; an item or a
/// text over its limit is left out of its record, which says so.
fn page(path: &Path, ask: &Ask<'_>) -> Result<Page, ReadRefusal> {
    let (database, id) = split(path).ok_or("label_session_id_invalid")?;
    Ok(with_read(database, |connection, form| {
        let session = match root_session(connection, form, id)? {
            Ok(session) => session,
            Err(reason) => return Ok(Err(reason)),
        };
        messages(connection, form, id, session, ask).map(Ok)
    })??)
}

/// The place of the message `id`'s session is being written into: the newest
/// one a turn is made of, unless it says it ended. No prompt is written before
/// that end, so an older one that never said so was left behind by a program
/// that died, and is read as it stands. A
/// command the person runs themselves (`!`) or a notice may be written beside an
/// answer under way and says nothing of it.
pub(crate) fn open_at(connection: &Connection, id: &str) -> rusqlite::Result<Option<u64>> {
    let newest = connection
        .query_row(
            &format!(
                "SELECT seq, CASE \
                 WHEN octet_length(data) > {SCAN_LIMIT_BYTES} OR NOT json_valid(data) THEN 0 \
                 WHEN type = 'assistant' \
                 THEN json_extract(data, '$.time.completed') IS NULL \
                 WHEN type = 'compaction' \
                 THEN coalesce(json_extract(data, '$.status') = 'running', 0) ELSE 0 END \
                 FROM session_message WHERE session_id = ?1 \
                 AND type IN ('user', 'assistant', 'compaction', 'idle') \
                 ORDER BY seq DESC LIMIT 1"
            ),
            [id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, bool>(1)?)),
        )
        .optional()?;
    Ok(newest.and_then(|(seq, open)| open.then(|| count(seq))))
}

/// Whether a place taken from session `id` still stands: the message on one
/// side of it is there, as OpenCode takes messages away from the end alone.
pub(crate) fn stands(connection: &Connection, id: &str, place: u64) -> rusqlite::Result<bool> {
    let place = i64::try_from(place).unwrap_or(i64::MAX);
    Ok(place == 0
        || connection
            .prepare("SELECT 1 FROM session_message WHERE session_id = ?1 AND seq IN (?2, ?3)")?
            .exists(params![id, place, place - 1])?)
}

fn messages(
    connection: &Connection,
    form: Form,
    id: &str,
    session: Session,
    ask: &Ask<'_>,
) -> rusqlite::Result<Page> {
    let own = session.identity().incarnation();
    let (span, moved) = ask.stand(|taken, place| {
        Ok::<_, rusqlite::Error>(taken == own && stands(connection, id, place)?)
    })?;
    let open = open_at(connection, id)?;
    // The message under way comes after every one that is whole, wherever a
    // notice was written beside it.
    let whole = open.unwrap_or(u64::MAX);
    let (from, before, order) = match span {
        Span::From(from) => (from, whole, "ASC"),
        Span::Before(before) => (0, before.min(whole), "DESC"),
    };
    let reader = Reader {
        connection,
        form,
        cwd: session.cwd.clone(),
        limit: i64::try_from(ask.limit).unwrap_or(i64::MAX),
    };
    let mut statement = connection.prepare(&format!(
        "{ROW} WHERE session_id = ?2 AND seq >= ?3 AND seq < ?4 ORDER BY seq {order}"
    ))?;
    let bound = |place: u64| i64::try_from(place).unwrap_or(i64::MAX);
    let mut found = statement.query(params![reader.limit, id, bound(from), bound(before)])?;
    let held = Held {
        identity: session.identity(),
        titles: (session.title, String::new()),
        choice: session.choice,
    };
    let mut page = Page::gather(held, (span, moved), ask.budget, || {
        found
            .next()?
            .map(|row| reader.record(&Row::of(row)?))
            .transpose()
    })?;
    // A read that reached the message under way ends before it.
    let reached = match span {
        Span::From(from) => !page.more && open.is_some_and(|open| open >= from),
        Span::Before(before) => before == u64::MAX,
    };
    if let Some(open) = open.filter(|_| reached) {
        let row = connection.query_row(
            &format!("{ROW} WHERE session_id = ?2 AND seq = ?3"),
            params![reader.limit, id, bound(open)],
            Row::of,
        )?;
        let (mut record, cost) = reader.record(&row)?;
        record.value["open"] = json!(true);
        page.open = Some(record);
        page.bytes += cost;
        page.end = open;
    }
    Ok(page)
}

/// A message's row, its data left out past the limit `?1`.
const ROW: &str = "SELECT rowid, seq, id, type, time_created, octet_length(data), \
     CASE WHEN octet_length(data) <= ?1 THEN data END FROM session_message";

struct Row {
    rowid: i64,
    seq: i64,
    id: String,
    kind: String,
    created: i64,
    bytes: i64,
    data: Option<String>,
}

impl Row {
    fn of(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            rowid: row.get(0)?,
            seq: row.get(1)?,
            id: row.get(2)?,
            kind: row.get(3)?,
            created: row.get(4)?,
            bytes: row.get(5)?,
            data: row.get(6)?,
        })
    }
}

/// What a row too long for a record still gives one: its fields without an
/// assistant's items, which are read one by one, and without the bytes of the
/// files a person attached.
const LIGHT: &str = "json_set(json_remove(data, '$.content', '$.files', '$.native'), '$.files', \
     json((SELECT json_group_array(json_remove(value, '$.data')) \
           FROM json_each(data, '$.files'))))";

/// An item within the limit `?2`; a longer one without what it printed, and
/// then without what it was asked, marked `over`.
fn item(column: &str) -> String {
    let printed = "'$.text', '$.native', '$.state.content', '$.state.metadata'";
    format!(
        "CASE WHEN octet_length({column}) <= ?2 THEN {column} \
         WHEN octet_length({column}) <= {SCAN_LIMIT_BYTES} AND json_valid({column}) THEN \
         json_set(CASE WHEN octet_length(json_remove({column}, {printed})) <= ?2 \
         THEN json_remove({column}, {printed}) \
         ELSE json_remove({column}, {printed}, '$.state.input') END, '$.over', json('true')) END"
    )
}

/// Makes records of one session's rows.
struct Reader<'a> {
    connection: &'a Connection,
    form: Form,
    cwd: Option<String>,
    limit: i64,
}

impl Reader<'_> {
    /// The message as its readers take it, with its cost: its own fields under
    /// their own names, `type`, `id`, `timestamp` and `cwd`, and every item of
    /// an assistant's in `content`. `over` says something was left out for its
    /// size, and `broken` that something is not the JSON it should be.
    fn record(&self, row: &Row) -> rusqlite::Result<(Record, u64)> {
        let mut cost = ROW_OVERHEAD_BYTES;
        let mut broken = false;
        let mut over = false;
        let data = match &row.data {
            Some(data) => Some(data.clone()),
            None => {
                over = true;
                self.connection.query_row(
                    &format!(
                        "SELECT CASE WHEN octet_length(light) <= ?2 THEN light END FROM \
                         (SELECT CASE WHEN ?3 <= {SCAN_LIMIT_BYTES} AND json_valid(data) \
                          THEN {LIGHT} END AS light FROM session_message WHERE rowid = ?1)"
                    ),
                    params![row.rowid, self.limit, row.bytes],
                    |row| row.get(0),
                )?
            }
        };
        let mut value = match data.as_deref().map(serde_json::from_str::<Value>) {
            Some(Ok(Value::Object(value))) => value,
            Some(_) => {
                broken = true;
                Map::new()
            }
            None => Map::new(),
        };
        cost += data.map_or(0, |data| data.len() as u64);
        if row.kind == "assistant" {
            let mut items = Items::default();
            if self.form == Form::Parts {
                self.items(
                    &format!(
                        "SELECT {} FROM session_part WHERE message_id = ?1 ORDER BY ordinal",
                        item("data")
                    ),
                    &row.id,
                    &mut items,
                )?;
            }
            match value.remove("content") {
                Some(Value::Array(own)) => items.found.extend(own),
                Some(_) => broken = true,
                None if row.data.is_none() => self.items(
                    &format!(
                        "SELECT {} FROM json_each((SELECT data FROM session_message \
                         WHERE id = ?1 AND octet_length(data) <= {SCAN_LIMIT_BYTES} \
                         AND json_valid(data)), '$.content') ORDER BY key",
                        item("value")
                    ),
                    &row.id,
                    &mut items,
                )?,
                None => {}
            }
            cost += items.bytes;
            broken |= items.broken;
            over |= items.over;
            value.insert("content".to_owned(), Value::Array(items.found));
        }
        let created = value
            .get("time")
            .and_then(|time| time["created"].as_u64())
            .unwrap_or(count(row.created));
        for (key, field) in [
            ("type", json!(row.kind)),
            ("id", json!(row.id)),
            ("timestamp", json!(created)),
            ("cwd", json!(self.cwd)),
        ] {
            value.insert(key.to_owned(), field);
        }
        for (key, set) in [("over", over), ("broken", broken)] {
            if set {
                value.insert(key.to_owned(), json!(true));
            }
        }
        Ok((
            Record {
                at: count(row.seq),
                value: Value::Object(value),
            },
            cost,
        ))
    }

    fn items(&self, sql: &str, message: &str, items: &mut Items) -> rusqlite::Result<()> {
        let mut statement = self.connection.prepare_cached(sql)?;
        let mut found = statement.query(params![message, self.limit])?;
        while let Some(row) = found.next()? {
            let Some(text) = row.get::<_, Option<String>>(0)? else {
                items.over = true;
                continue;
            };
            items.bytes += text.len() as u64 + ROW_OVERHEAD_BYTES;
            if items.bytes > ITEMS_LIMIT_BYTES {
                items.over = true;
                break;
            }
            match serde_json::from_str::<Value>(&text) {
                Ok(item) => {
                    items.over |= item["over"] == true;
                    items.found.push(item);
                }
                Err(_) => items.broken = true,
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Items {
    found: Vec<Value>,
    bytes: u64,
    over: bool,
    broken: bool,
}

/// The items of an assistant's message.
pub(crate) fn items(message: &Value) -> impl Iterator<Item = &Value> {
    message["content"].as_array().into_iter().flatten()
}

/// The tool calls of an assistant's message, each with its result once it has
/// one.
pub(crate) fn calls(message: &Value) -> impl Iterator<Item = &Value> {
    items(message).filter(|item| item["type"] == "tool")
}

/// Whether a call has its result.
pub(crate) fn ended(call: &Value) -> bool {
    matches!(
        call["state"]["status"].as_str(),
        Some("completed" | "error")
    )
}

/// Whether a call's result says it failed: a call OpenCode ended with an error,
/// a refused one among them, or a command that exited with another code than 0.
pub(crate) fn failed(call: &Value) -> bool {
    let state = &call["state"];
    state["status"] == "error"
        || state["metadata"]["exit"]
            .as_i64()
            .is_some_and(|code| code != 0)
}

/// What a call's result says, as the model reads it.
pub(crate) fn printed(call: &Value) -> String {
    let mut texts = Vec::new();
    crate::collect_text(Some(&call["state"]["content"]), &mut texts);
    texts.join("\n")
}

/// OpenCode's own question tool.
const QUESTION_TOOL: &str = "question";

/// The job a notice of background work that ended is about: its kind and id.
pub(crate) fn background(message: &Value) -> Option<(&str, &str)> {
    let about = &message["metadata"];
    match about["source"].as_str()? {
        kind @ "shell" => Some((kind, about["shellID"].as_str()?)),
        kind @ "subagent" => Some((kind, about["childID"].as_str()?)),
        _ => None,
    }
}

/// One message as a conversation event.
pub(crate) fn parse_line(item: &Value) -> LineResult {
    if item["open"] == true {
        return LineResult::Ignore;
    }
    let at = match crate::timestamp_ms(item.get("timestamp")) {
        Ok(at) => at,
        Err(reason) => return LineResult::Skip(reason),
    };
    let text = item["text"].as_str();
    match item["type"].as_str() {
        // `turn` counts one that is not the JSON it should be.
        Some("user" | "synthetic") if item["broken"] == true => LineResult::Ignore,
        Some("user") => {
            let Some(text) = text else {
                return LineResult::Skip(SkipReason::ConversationCapacity);
            };
            let images = files(item).count() as u32;
            LineResult::Event(if crate::has_injected_prefix(text) {
                ConversationEvent::new("user", EventKind::Injected, at, text)
            } else {
                ConversationEvent::new("user", EventKind::Human, at, text.trim())
                    .with_images(images)
            })
        }
        // What a plugin gave the model stands in a message of its own, and so
        // does a notice of background work, which quotes what that work said.
        Some("synthetic") => match text {
            Some(text) => LineResult::Event(
                ConversationEvent::new("user", EventKind::Injected, at, text)
                    .with_provider_injected(background(item).is_none()),
            ),
            None => LineResult::Skip(SkipReason::ConversationCapacity),
        },
        Some("compaction") if item["status"] == "completed" => LineResult::Event(
            ConversationEvent::new("system", EventKind::Injected, at, "").with_context_reset(true),
        ),
        Some("assistant") => {
            let said: Vec<&str> = items(item)
                .filter(|item| item["type"] == "text")
                .filter_map(|item| item["text"].as_str())
                .filter(|text| !text.trim().is_empty())
                .collect();
            let event = (!said.is_empty()).then(|| {
                ConversationEvent::new("assistant", EventKind::Assistant, at, said.join("\n\n"))
            });
            let mut found = GithubSightings::default();
            for call in calls(item).filter(|call| ended(call)) {
                let at = call["time"]["completed"].as_u64().unwrap_or(at);
                let printed = crate::sightings_in(&[&printed(call)], at);
                found.prs.extend(printed.prs);
                found.issues.extend(printed.issues);
            }
            LineResult::Step(event, found)
        }
        // A switch of agent, model or folder, the instructions OpenCode gave
        // the model, a skill's text, a command the person ran themselves, a
        // turn's end: no one's words in the conversation.
        _ => LineResult::Ignore,
    }
}

/// The pictures a person attached.
pub(crate) fn files(message: &Value) -> impl Iterator<Item = &Value> {
    message["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|file| {
            file["mime"]
                .as_str()
                .is_some_and(|mime| mime.starts_with("image/"))
        })
}

/// What a message says of its turn: a question put to the operator or
/// answered, and how the turn ended. The operator's message starts a turn
/// through its event; one whose words were left out for their size starts it
/// here. A turn that failed ended in no way of its own: OpenCode's screen says
/// what it waits for.
pub(crate) fn turn(item: &Value) -> Result<Option<TurnMark>, SkipReason> {
    if item["broken"] == true {
        return Err(SkipReason::MalformedRecord);
    }
    match item["type"].as_str() {
        Some("user") if item["text"].is_null() => Ok(Some(TurnMark::HumanTurn)),
        Some("idle") => Ok(match item["outcome"].as_str() {
            Some("succeeded") => Some(TurnMark::Completed { turn: None }),
            Some("interrupted") => Some(TurnMark::Interrupted),
            _ => None,
        }),
        Some("assistant") => {
            let mut marks = Vec::new();
            for call in calls(item).filter(|call| call["name"] == QUESTION_TOOL) {
                let asked = call["state"]["status"] == "running";
                // A call whose words are still being written asks nothing yet.
                if !asked && !ended(call) {
                    continue;
                }
                if marks.len() == crate::turns::native::TOOL_MARK_LIMIT {
                    return Err(SkipReason::UserTurnCapacity);
                }
                let id =
                    crate::turns::native::id(call.get("id"))?.ok_or(SkipReason::UserTurnInvalid)?;
                marks.push(if asked {
                    ToolTurnMark::Asked {
                        call: id,
                        content: crate::turns::native::question_content(&call["state"]["input"]),
                    }
                } else {
                    ToolTurnMark::Answered { call: id }
                });
            }
            Ok((!marks.is_empty()).then_some(TurnMark::Tools(marks)))
        }
        _ => Ok(None),
    }
}

/// The file OpenCode keeps the bytes of an attached picture in, beside its
/// database: a record names them by their digest (`media:<digest>`).
pub(crate) fn kept_file(database: &Path, uri: &str) -> Option<PathBuf> {
    let digest = uri.strip_prefix("media:")?;
    (digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| database.with_file_name("blobs").join(digest))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A listing names the operator's conversations written in its time, the
    /// newest first, and the folder of each; the title OpenCode 1 gave one that
    /// nobody named is none.
    #[test]
    fn a_listing_names_the_operators_sessions_by_when_they_were_written() {
        let home = tempfile::tempdir().unwrap();
        let folder = hide_platform::fs::identity::canonical(home.path()).unwrap();
        let database = folder.join("opencode.db");
        assert!(listed_in(&database, 0, u64::MAX, 9).unwrap().is_empty());
        assert!(!keeps(&database, "ses_a").unwrap());
        let checkout = hide_platform::path::to_wire(&folder).unwrap();
        let server = Connection::open(&database).unwrap();
        server
            .execute_batch(
                &include_str!("../tests/fixtures/adapters/opencode-2.6.7/moved.sql")
                    .replace("/work/app", &checkout),
            )
            .unwrap();
        let listed = |since, until| {
            listed_in(&database, since, until, 9)
                .unwrap()
                .into_iter()
                .map(|session| (session.id, session.written_ms))
                .collect::<Vec<_>>()
        };
        let all = listed(0, u64::MAX);
        let ids: Vec<&str> = all.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "ses_d457a6f06ffe0kHmKn3DKuHlCm",
                "ses_d457c00f9ffehMZtKL0shF2uGq",
                "ses_d457da370ffejrYTN83Erf2GWO",
            ],
            "the subagent's is none of them"
        );
        assert_eq!(all[0].1, 1_798_425_645_413, "its last message");
        assert_eq!(listed(all[1].1, all[0].1 - 1), all[1..2]);
        assert_eq!(
            newest_in(&database, folder.to_str().unwrap()).unwrap(),
            Some(all[0].0.clone())
        );
        assert!(keeps(&database, ids[1]).unwrap());

        // Past the sessions a listing looks at the newest are still answered.
        let begun = |from: i64, to: i64| {
            server
                .execute(
                    "WITH RECURSIVE n(i) AS (SELECT ?1 UNION ALL SELECT i + 1 FROM n WHERE i < ?2) \
                     INSERT INTO session_v2 (id, project_id, slug, directory, version, \
                     time_created, time_updated) SELECT 'ses_new' || i, project_id, 'new', \
                     '/elsewhere', version, 1900000000000 + i, 1900000000000 + i \
                     FROM n, (SELECT project_id, version FROM session_v2 LIMIT 1)",
                    params![from, to],
                )
                .unwrap()
        };
        let newest = || newest_in(&database, folder.to_str().unwrap()).unwrap();
        begun(1, LISTED_ROWS - 1);
        assert_eq!(newest(), None, "older than what it answers with");
        let still = |until| listed_in(&database, 0, until, 9).unwrap();
        assert_eq!(still(all[0].1).len(), 1, "the last a listing looks at");
        begun(LISTED_ROWS, LISTED_ROWS);
        assert!(still(all[0].1).is_empty());
        assert_eq!(still(u64::MAX).len(), 9);
        assert!(
            read_session(&database.join(ids[0])).is_ok(),
            "named, it answers"
        );

        let title = |given: &str| {
            server
                .execute(
                    "UPDATE session_v2 SET title = ?1 WHERE id = ?2",
                    [given, ids[2]],
                )
                .unwrap();
            read_session(&database.join(ids[2])).unwrap().title
        };
        assert_eq!(title("New session - 2026-11-01T02:03:04.567Z"), "");
        assert_eq!(title("New session - 로그인"), "New session - 로그인");
    }
}

//! Hermes Agent's sessions, read from its one SQLite database.
//!
//! Hermes keeps every session of an account in `state.db` in its own folder
//! (`HERMES_HOME`): a `sessions` row names the session's folder, title and
//! model, and its `messages` rows are the conversation in the order of their
//! ids. A session has no file, so a reader names it as a path below the
//! database, `<...>/state.db/<session id>` ([`split`]); every reader that
//! takes a session by its path takes this one the same way, in the account
//! the database lies in, and no such file is ever opened.
//!
//! A row becomes one record ([`Record`]) whose offset is the row's id, so
//! the conversation, turn, tool, link and thread readers read it as they read
//! a line of a session file. Ids only grow and are never used again, but
//! Hermes changes rows it wrote: it takes messages back (`/undo`), rewrites
//! one in place (a prompt that names a file or a picture, a reply held back
//! and then shown), withdraws one alone, and writes a whole conversation anew.
//! [`Session::stands`] says whether a position still means what it did, and a
//! session where it does not is read from its start again.
//!
//! What a session shows is what Hermes shows ([`SHOWN`]): the messages in
//! use and those a compaction archived, never one that was taken back. A
//! compaction writes the messages it keeps once more, as copies carrying the
//! place of the first (`display_order`); only the first is read.
//!
//! The database's shape is told by the columns a read needs, never by its
//! `schema_version`: Hermes adds columns without raising the number and
//! raises it for changes of data alone (`persistence/sqlite/_schema_ddl.py`).
//! A database without one of them is refused as [`SCHEMA_UNKNOWN`]. Read on
//! version 35 (Hermes 1.1.0 and 1.1.1, 2026-12-26); the newest of the columns,
//! `transcript_revision`, came with version 32.

use std::path::{Path, PathBuf};

use anyhow::anyhow;
use hide_agent_adapter::AccountKey;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value, json};

use crate::account::{Accounts, Root};
use crate::catalog::{Catalog, is_jsonl};
use crate::label_owner::valid_native_id;
use crate::links::Links;
use crate::source::FileIdentity;
use crate::source::facts::Header;
use crate::store::{Records, SessionFiles, Store};
use crate::turns::{ToolTurnMark, TurnMark};
use crate::usage::{Counted, kept};
use crate::{
    Agent, ConfirmedLabelSession, ConversationEvent, EventKind, LineResult, ReadRefusal,
    RootRefusal, SessionError, SkipReason,
};

/// Why a database whose tables lack a column these reads need is refused.
pub const SCHEMA_UNKNOWN: &str = "hermes_db_schema_unknown";

const REASONS: crate::sqlite::Reasons = crate::sqlite::Reasons {
    busy: "hermes_db_busy",
    unreadable: "hermes_db_unreadable",
    changed: "hermes_db_changed",
    work: "hermes_db_work_capacity",
};

pub(crate) static STORE: Store = Store {
    below_home: None,
    checked_path,
    locate: |accounts, identity, cwd, _| locate(accounts, identity, cwd),
    proof: |_, path, reported_id, cwd| proof(path, reported_id, cwd),
    header: Some(|_, path| header(path)),
    // `hermes --resume <id>` opens the session its database keeps under
    // that id whichever folder it is started in, so the session's own
    // row is the route's proof.
    route: Some(|_, path, id, cwd| proof(path, Some(id), cwd.to_str()).map(drop)),
    // The proof and the look are each one read of the session's own row,
    // so nothing between them can put another session in its place.
    activity: |_, _, path, before| Ok((activity(path)?, before.incarnation)),
    account,
    records: Records::Rows,
    catalog: Catalog::Folders(|root, since| {
        worked_folders(&root.place, since).map_err(String::from)
    }),
    links: Links::Rows(changed),
    // Hermes keeps totals with no day; Hide keeps its calls.
    usage: Some(Counted {
        folders: |accounts, agent| vec![kept::folder(accounts.home(), agent)],
        files: SessionFiles::Named(is_jsonl),
        begin: |_, _, _, _| Ok(kept::begin()),
    }),
    title: |_, _, _, parsed| parsed.title.clone(),
    unread_forms: &[SCHEMA_UNKNOWN],
    standing: None,
    subagents: None,
};

/// SQLite's work in one read, past what a page of the smallest rows takes.
const SQL_STEPS: usize = 8_000_000;
/// A row's cost to a read's budget beside its text.
const ROW_OVERHEAD_BYTES: u64 = 64;
/// The longest title and folder a session row may name to be read.
const TITLE_LIMIT_BYTES: i64 = 4 * 1024;
const FOLDER_LIMIT_BYTES: i64 = 4 * 1024;
/// The longest metadata a message row may carry to be read.
const METADATA_LIMIT_BYTES: i64 = 64 * 1024;
/// The sessions a listing looks at, the ones Hermes last saw active first
/// (its own index, `idx_sessions_effective_activity`), subagents' among them.
/// An account keeps every session it ever ran, so an older one is left out of
/// a listing rather than the listing refused; a read that names it answers.
const LISTED_ROWS: i64 = 4096;

/// The columns every read here needs, by table.
const COLUMNS: [(&str, &[&str]); 3] = [
    (
        "sessions",
        &[
            "id",
            "created_source",
            "model",
            "model_config",
            "started_at",
            "cwd",
            "title",
            "title_source",
            "rewind_count",
            "transcript_revision",
            "last_activity_at",
        ],
    ),
    (
        "messages",
        &[
            "id",
            "session_id",
            "role",
            "content",
            "tool_call_id",
            "tool_calls",
            "tool_name",
            "timestamp",
            "finish_reason",
            "reasoning",
            "reasoning_content",
            "_compressed_summary",
            "active",
            "compacted",
            "display_kind",
            "display_metadata",
            "api_content",
            "display_order",
        ],
    ),
    ("session_model_usage", &["session_id", "model", "task"]),
];

/// The rows of a session its reader reads, as the module documentation says;
/// a summary a compaction wrote stands for the compaction even where Hermes
/// merged it into a copy.
const SHOWN: &str = "(active = 1 OR compacted = 1) \
     AND (coalesce(display_order, id) = id OR _compressed_summary = 1)";

/// A session a subagent runs, as Hermes tells one (`_DELEGATE_CHILD_SQL`,
/// `persistence/sqlite/conversation/_store/sql_common.py`). A conversation the
/// operator branched, one `/new` opened and one a compaction carried on name
/// a parent too and are sessions of their own.
const DELEGATED: &str = "((coalesce(json_extract(config, '$._delegate_from'), '') <> '' \
         OR coalesce(created_source, '') = 'subagent') \
     AND json_extract(config, '$._reset_from') IS NULL \
     AND json_extract(config, '$._chat_adopted') IS NULL)";

/// `sessions` with its `model_config` as `config`, an unreadable one as `{}`.
const SESSIONS: &str = "(SELECT *, CASE WHEN json_valid(model_config) THEN model_config \
     ELSE '{}' END AS config FROM sessions)";

/// The database a session's path lies below, and the session's id.
pub(crate) fn split(path: &Path) -> Option<(&Path, &str)> {
    let id = path
        .file_name()?
        .to_str()
        .filter(|id| valid_native_id(id))?;
    Some((path.parent()?, id))
}

/// `path` resolved, refused unless it names a session directly below the
/// database of the account `root`, with no link on the way to it.
fn checked_path(root: &Root, path: &Path) -> std::result::Result<PathBuf, RootRefusal> {
    let (database, id) = split(path).ok_or(RootRefusal::Outside)?;
    let checked = crate::native_file::checked_path_under(&root.anchor, root.suffix(), &root.place)?;
    if database != root.place
        && hide_platform::fs::identity::canonical(database)
            .ok()
            .as_ref()
            != Some(&checked)
    {
        return Err(RootRefusal::Outside);
    }
    Ok(checked.join(id))
}

/// One read of `database`, once its tables are known to hold what the reads
/// here need.
fn with_read<T>(
    database: &Path,
    read: impl FnOnce(&Connection) -> rusqlite::Result<T>,
) -> std::result::Result<T, ReadRefusal> {
    let folder = database
        .parent()
        .ok_or_else(|| ReadRefusal::from(REASONS.unreadable))?;
    crate::sqlite::with_read(
        folder,
        Path::new(""),
        database,
        &REASONS,
        SQL_STEPS,
        |connection| {
            if !known_shape(connection)? {
                return Ok(None);
            }
            read(connection).map(Some)
        },
    )?
    .map_err(|error: rusqlite::Error| crate::sqlite::refusal(&REASONS, &error))?
    .ok_or_else(|| ReadRefusal::from(SCHEMA_UNKNOWN))
}

fn known_shape(connection: &Connection) -> rusqlite::Result<bool> {
    for (table, columns) in COLUMNS {
        let held = connection
            .prepare("SELECT name FROM pragma_table_info(?1)")?
            .query_map([table], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if columns
            .iter()
            .any(|column| !held.iter().any(|name| name == column))
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// What a session's own row says of it, and how far its messages reach.
pub(crate) struct Session {
    /// The folder it runs in; Hermes records none for a conversation opened
    /// with `/new` (1.1.1).
    cwd: Option<String>,
    title: String,
    /// The operator gave the title (`title_source` `user`), not Hermes.
    titled_by_operator: bool,
    /// The model the session runs with now.
    model: Option<String>,
    /// Every model call of the conversation ran with `model`: Hermes counts
    /// its calls by model, never beside the message a call wrote.
    one_model: bool,
    delegated: bool,
    started_ms: u64,
    /// How often Hermes took messages back.
    rewinds: u64,
    /// How often Hermes rewrote a message in place, which its own readers key
    /// on too (`messages_transcript_revision_update`,
    /// `messages_display_revision_update`). A turn alone does not move it: 0
    /// over six turns whose prompts each carried a plugin's context, 2 over
    /// eight with commands and an interruption (1.1.1, 2026-12-26).
    revision: u64,
    /// The messages out of the conversation: neither in use nor archived. One
    /// that Hermes withdraws alone moves neither count above. A proof counts
    /// them as all less the shown, each from an index of Hermes's own
    /// (`idx_messages_session_active`, `idx_messages_display_page`) and no row:
    /// 0.8 ms for 20,000 messages, where reading the rows took 5.5 ms.
    withdrawn: u64,
    /// The oldest message's id, `u64::MAX` with none.
    first: u64,
    /// The id after the newest message's, 0 for a session with none.
    reach: u64,
    /// When the newest message was written, else when the session began.
    written_ms: u64,
}

impl Session {
    /// What the messages already written say: it changes when Hermes changes
    /// one of them, and stays as it is when Hermes adds one.
    pub(crate) fn identity(&self) -> FileIdentity {
        let half = |count: u64| u64::from(u32::try_from(count).unwrap_or(u32::MAX));
        FileIdentity {
            first: self.started_ms,
            second: self.revision,
            high: (half(self.rewinds) << 32) | half(self.withdrawn),
        }
    }

    /// Whether `position`, taken when the session was `incarnation`, still
    /// stands after the messages read before it. Hermes writing the whole
    /// conversation anew deletes every row and moves no count, but leaves no
    /// message before the position.
    pub(crate) fn stands(&self, incarnation: &str, position: u64) -> bool {
        self.identity().incarnation() == incarnation && (position == 0 || self.first < position)
    }

    /// The title Hermes gave and the one the operator gave, the one that is
    /// not set empty.
    pub(crate) fn titles(&self) -> (String, String) {
        if self.titled_by_operator {
            (String::new(), self.title.clone())
        } else {
            (self.title.clone(), String::new())
        }
    }

    pub(crate) fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }
}

fn session(connection: &Connection, id: &str) -> rusqlite::Result<Option<Session>> {
    let row = connection
        .query_row(
            &format!(
                "SELECT started_at, rewind_count, \
                 CASE WHEN octet_length(cwd) <= {FOLDER_LIMIT_BYTES} THEN cwd END, \
                 CASE WHEN octet_length(title) <= {TITLE_LIMIT_BYTES} THEN title END, \
                 title_source, model, {DELEGATED}, \
                 (SELECT count(DISTINCT model) = 1 AND min(model) = s.model \
                  FROM session_model_usage WHERE session_id = s.id AND task = ''), \
                 transcript_revision, \
                 (SELECT count(*) FROM messages WHERE session_id = s.id) \
                  - (SELECT count(*) FROM messages \
                     WHERE session_id = s.id AND (active = 1 OR compacted = 1)), \
                 (SELECT min(id) FROM messages WHERE session_id = s.id) \
                 FROM {SESSIONS} s WHERE id = ?1"
            ),
            [id],
            |row| {
                Ok(Session {
                    started_ms: milliseconds(row.get(0)?),
                    rewinds: count(row.get(1)?),
                    cwd: row
                        .get::<_, Option<String>>(2)?
                        .filter(|cwd| !cwd.trim().is_empty()),
                    title: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    titled_by_operator: row.get::<_, Option<String>>(4)?.as_deref() == Some("user"),
                    model: row.get(5)?,
                    delegated: row.get(6)?,
                    one_model: row.get::<_, Option<bool>>(7)?.unwrap_or(false),
                    revision: count(row.get(8)?),
                    withdrawn: count(row.get(9)?),
                    first: row.get::<_, Option<i64>>(10)?.map_or(u64::MAX, count),
                    reach: 0,
                    written_ms: 0,
                })
            },
        )
        .optional()?;
    let Some(mut session) = row else {
        return Ok(None);
    };
    // The newest row is not always the newest message: a compaction writes
    // its copies last, with the times of the messages they repeat.
    let newest = connection
        .query_row(
            &format!(
                "SELECT id, (SELECT max(timestamp) FROM messages WHERE session_id = ?1) \
                 FROM messages WHERE session_id = ?1 AND {SHOWN} ORDER BY id DESC LIMIT 1"
            ),
            [id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?)),
        )
        .optional()?;
    (session.reach, session.written_ms) = match newest {
        Some((id, at)) => (count(id) + 1, milliseconds(at)),
        None => (0, session.started_ms),
    };
    Ok(Some(session))
}

/// A count or a row's id, neither of which is ever below 0.
fn count(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

/// Hermes writes a time as seconds with a fraction.
fn milliseconds(seconds: f64) -> u64 {
    (seconds * 1000.0).round() as u64
}

/// The session `path` names, refused when the database holds none or a
/// subagent runs it.
fn root_session(
    connection: &Connection,
    id: &str,
) -> rusqlite::Result<std::result::Result<Session, &'static str>> {
    Ok(match session(connection, id)? {
        None => Err("session_file_missing"),
        Some(session) if session.delegated => Err("label_session_not_root"),
        Some(session) => Ok(session),
    })
}

fn read_session(path: &Path) -> std::result::Result<Session, ReadRefusal> {
    let (database, id) = split(path).ok_or("label_session_id_invalid")?;
    Ok(with_read(database, |connection| {
        root_session(connection, id)
    })??)
}

/// Proves that `path` names a session of the operator's, from the session's
/// own row. The id a pane reports, which only the chat in it says, proves it
/// alone, as it resumes it alone: Hermes opens a conversation from any folder,
/// so the pane that took it over can stand in another one. With no id reported
/// the session has to have run in `cwd`. Its reach counts messages by their ids, as
/// its conversation read does. A session has no file of its own to watch, so
/// none is named.
fn proof(
    path: &Path,
    reported_id: Option<&str>,
    cwd: Option<&str>,
) -> anyhow::Result<ConfirmedLabelSession> {
    let (_, id) = split(path).ok_or_else(|| anyhow!("label_session_id_invalid"))?;
    if reported_id.is_some_and(|reported| reported != id) {
        return Err(anyhow!("label_session_id_mismatch"));
    }
    let session = read_session(path).map_err(anyhow::Error::new)?;
    if reported_id.is_none() {
        let unconfirmed = || anyhow!("label_session_cwd_unconfirmed");
        let cwd = cwd.ok_or_else(unconfirmed)?;
        let own = session.cwd.as_deref().ok_or_else(unconfirmed)?;
        let canonical = |path: &str| hide_platform::fs::identity::canonical(Path::new(path)).ok();
        if own != cwd && canonical(own).is_none_or(|own| Some(own) != canonical(cwd)) {
            return Err(anyhow!("label_session_cwd_mismatch"));
        }
    }
    Ok(ConfirmedLabelSession {
        owner: crate::label_owner::reference_token(Agent::Hermes, "id", id)
            .ok_or_else(|| anyhow!("label_session_id_invalid"))?,
        native_session_id: Some(id.to_owned()),
        source_path: None,
        incarnation: session.identity().incarnation(),
        bytes: session.reach,
    })
}

/// The id, folder and start of the session `path` names.
fn header(path: &Path) -> anyhow::Result<Header> {
    let (_, id) = split(path).ok_or_else(|| anyhow!("label_session_id_invalid"))?;
    let session = read_session(path).map_err(anyhow::Error::new)?;
    Ok(Header {
        id: id.to_owned(),
        cwd: session
            .cwd
            .map(PathBuf::from)
            .ok_or_else(|| anyhow!("label_session_cwd_unconfirmed"))?,
        opened_at_unix_ms: Some(session.started_ms),
    })
}

/// The path of the reported session, or with none reported of the newest one
/// the operator started in `cwd`.
fn locate(
    accounts: &Accounts,
    identity: Option<&crate::SessionIdentity>,
    cwd: Option<&str>,
) -> crate::Result<PathBuf> {
    let database = &accounts
        .root(Agent::Hermes)
        .ok_or(SessionError::SessionFileMissing)?
        .place;
    let cwd = cwd.ok_or(SessionError::CwdUnavailable)?;
    let (path, reported_id) = match identity {
        Some(crate::SessionIdentity::Path(path)) => (path.clone(), None),
        Some(crate::SessionIdentity::Id(id)) if valid_native_id(id) => {
            (database.join(id), Some(id.as_str()))
        }
        Some(_) => return Err(SessionError::SessionFileMissing),
        None => {
            let newest = newest_in(database, cwd)
                .map_err(|refusal| SessionError::unproven(&anyhow::Error::new(refusal)))?
                .ok_or(SessionError::SessionFileMissing)?;
            (database.join(newest), None)
        }
    };
    crate::confirm_session_file(accounts, Agent::Hermes, &path, reported_id, Some(cwd))
        .map_err(|error| SessionError::unproven(&error))?;
    Ok(path)
}

/// One of the operator's sessions as a listing names it.
struct Listed {
    id: String,
    cwd: Option<String>,
    /// When its newest message was written, else when it began.
    written_ms: u64,
    /// Its newest message and how often what it wrote before changed.
    stamp: String,
}

/// The operator's sessions written from `since` to `until`, in milliseconds,
/// newest first and at most `limit`, from the [`LISTED_ROWS`] a listing looks
/// at.
fn listed(
    connection: &Connection,
    since: u64,
    until: u64,
    limit: i64,
) -> rusqlite::Result<Vec<Listed>> {
    connection
        .prepare(&format!(
            "SELECT id, CASE WHEN octet_length(cwd) <= {FOLDER_LIMIT_BYTES} THEN cwd END, \
             coalesce((SELECT max(timestamp) FROM messages WHERE session_id = s.id), started_at) \
             AS written, \
             coalesce((SELECT max(id) FROM messages WHERE session_id = s.id), 0), \
             transcript_revision, rewind_count \
             FROM (SELECT * FROM {SESSIONS} \
                   ORDER BY coalesce(last_activity_at, started_at) DESC, started_at DESC \
                   LIMIT {LISTED_ROWS}) s \
             WHERE NOT {DELEGATED} AND round(written * 1000.0) BETWEEN ?1 AND ?2 \
             ORDER BY written DESC, id LIMIT ?3"
        ))?
        .query_map(params![since as f64, until as f64, limit], |row| {
            let (newest, revision, rewinds): (i64, i64, i64) =
                (row.get(3)?, row.get(4)?, row.get(5)?);
            Ok(Listed {
                id: row.get(0)?,
                cwd: row.get(1)?,
                written_ms: milliseconds(row.get(2)?),
                stamp: format!("{newest}:{revision}:{rewinds}"),
            })
        })?
        .collect()
}

/// The operator's sessions in `database` written from `since` to `until`,
/// each as its path below it, a stamp that changes with its messages and when
/// it was last written; none with no database there. One that names no folder
/// is left out: only the pane that shows it proves whose it is.
fn changed(
    database: &Path,
    since: u64,
    until: u64,
    limit: i64,
) -> std::result::Result<Vec<(PathBuf, String, u64)>, ReadRefusal> {
    if crate::sqlite::absent(database) {
        return Ok(Vec::new());
    }
    Ok(with_read(database, |connection| {
        listed(connection, since, until, limit)
    })?
    .into_iter()
    .filter(|session| session.cwd.is_some() && valid_native_id(&session.id))
    .map(|session| (database.join(session.id), session.stamp, session.written_ms))
    .collect())
}

fn newest_in(database: &Path, cwd: &str) -> std::result::Result<Option<String>, ReadRefusal> {
    let expected = hide_platform::fs::identity::canonical(Path::new(cwd))
        .map_err(|_| "session_cwd_unavailable")?;
    Ok(with_read(database, |connection| {
        listed(connection, 0, u64::MAX, crate::sqlite::SEARCH_ROWS)
    })?
    .into_iter()
    .find(|session| {
        valid_native_id(&session.id)
            && session.cwd.as_deref().is_some_and(|own| {
                hide_platform::fs::identity::canonical(Path::new(own))
                    .is_ok_and(|own| own == expected)
            })
    })
    .map(|session| session.id))
}

/// The account whose database of Hermes's keeps session `id`, each database
/// asked once however many accounts name it. One that is not there keeps
/// none; one that cannot be read refuses the answer rather than naming
/// another account.
fn account(
    accounts: &Accounts,
    agent: Agent,
    id: &str,
) -> std::result::Result<AccountKey, ReadRefusal> {
    if !valid_native_id(id) {
        return Err("session_id_invalid".into());
    }
    let mut asked = Vec::new();
    let mut holding = None;
    for (key, root) in accounts.roots(agent) {
        let database = hide_platform::fs::identity::canonical(&root.place)
            .unwrap_or_else(|_| root.place.clone());
        if asked.contains(&database) {
            continue;
        }
        if keeps(&database, id)? && holding.replace(key.clone()).is_some() {
            return Err(crate::session_account::AMBIGUOUS.into());
        }
        asked.push(database);
    }
    holding.ok_or_else(|| RootRefusal::Missing.reason().into())
}

/// Whether the account's database keeps session `id`; `false` with no
/// database there.
fn keeps(database: &Path, id: &str) -> std::result::Result<bool, ReadRefusal> {
    if crate::sqlite::absent(database) {
        return Ok(false);
    }
    with_read(database, |connection| {
        connection
            .query_row("SELECT 1 FROM sessions WHERE id = ?1", [id], |_| Ok(()))
            .optional()
            .map(|found| found.is_some())
    })
}

/// The folders the operator's sessions in `database` worked in since `since`,
/// each session's with when it was last written; none with no database there.
fn worked_folders(
    database: &Path,
    since: u64,
) -> std::result::Result<Vec<(PathBuf, u64)>, ReadRefusal> {
    if crate::sqlite::absent(database) {
        return Ok(Vec::new());
    }
    Ok(with_read(database, |connection| {
        listed(connection, since, u64::MAX, crate::sqlite::SEARCH_ROWS)
    })?
    .into_iter()
    .filter_map(|session| Some((PathBuf::from(session.cwd?), session.written_ms)))
    .filter(|(cwd, _)| cwd.is_absolute())
    .collect())
}

/// How far the session reaches with the changes Hermes made to its messages,
/// and when it was last written.
fn activity(
    path: &Path,
) -> std::result::Result<crate::session_activity::SessionActivity, ReadRefusal> {
    let session = read_session(path)?;
    Ok(crate::session_activity::SessionActivity {
        modified_at_unix_ms: session.written_ms,
        // A change to a message already written has no time and adds none, so
        // it moves this alone and the page a reader keeps is read again.
        bytes: session.reach + session.revision + session.rewinds + session.withdrawn,
        write_mark: Some(session.reach),
    })
}

/// One message of a session: the id of its row and what the row says, in the
/// one shape every reader of Hermes's records takes ([`shape`]).
pub(crate) struct Record {
    pub(crate) id: u64,
    pub(crate) value: Value,
}

/// Which messages of a session a read takes.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Span {
    /// From this id on, oldest first.
    From(u64),
    /// Up to this id, the newest of them that fit.
    Before(u64),
}

/// The messages one read took.
pub(crate) struct Page {
    pub(crate) session: Session,
    /// In the order they were written.
    pub(crate) records: Vec<Record>,
    /// The id the read began at, 0 where the session begins.
    pub(crate) start: u64,
    /// The id after the last message read.
    pub(crate) end: u64,
    /// The read's budget ended before the messages it was asked for did.
    pub(crate) more: bool,
    pub(crate) bytes: u64,
}

/// The messages of the session `path` names that `span` asks for, within
/// `budget` bytes of rows (one row at least), chosen once the session is
/// known; a text or a list of calls over `row_limit` is left out of its
/// record, which says so.
pub(crate) fn page(
    path: &Path,
    budget: u64,
    row_limit: usize,
    span: impl FnOnce(&Session) -> Span,
) -> std::result::Result<Page, ReadRefusal> {
    let (database, id) = split(path).ok_or("label_session_id_invalid")?;
    Ok(with_read(database, |connection| {
        let session = match root_session(connection, id)? {
            Ok(session) => session,
            Err(reason) => return Ok(Err(reason)),
        };
        let span = span(&session);
        rows(connection, id, session, span, budget, row_limit).map(Ok)
    })??)
}

fn rows(
    connection: &Connection,
    id: &str,
    session: Session,
    span: Span,
    budget: u64,
    row_limit: usize,
) -> rusqlite::Result<Page> {
    let (condition, order, edge) = match span {
        Span::From(from) => ("id >= ?2", "ASC", from),
        Span::Before(before) => ("id < ?2", "DESC", before),
    };
    let kept = |column: &str, limit: &str| {
        format!(
            "CASE WHEN typeof({column}) = 'text' AND octet_length({column}) <= {limit} \
             THEN {column} END, coalesce(octet_length({column}), 0)"
        )
    };
    let mut statement = connection.prepare(&format!(
        "SELECT id, role, timestamp, {content}, {calls}, {reasoning}, {metadata}, \
         tool_call_id, tool_name, finish_reason, display_kind, _compressed_summary, {sent} \
         FROM messages WHERE session_id = ?1 AND {condition} AND {SHOWN} ORDER BY id {order}",
        content = kept("content", "?3"),
        calls = kept("tool_calls", "?3"),
        reasoning = kept("coalesce(reasoning_content, reasoning)", "?3"),
        metadata = kept("display_metadata", &METADATA_LIMIT_BYTES.to_string()),
        sent = kept("api_content", "?3"),
    ))?;
    let mut found = statement.query(params![
        id,
        i64::try_from(edge).unwrap_or(i64::MAX),
        i64::try_from(row_limit).unwrap_or(i64::MAX)
    ])?;
    let mut page = Page {
        records: Vec::new(),
        start: edge,
        end: edge,
        more: false,
        bytes: 0,
        session,
    };
    while let Some(row) = found.next()? {
        let row = Row::of(row)?;
        let cost = row.kept_bytes() + ROW_OVERHEAD_BYTES;
        if !page.records.is_empty() && page.bytes + cost > budget {
            page.more = true;
            break;
        }
        page.bytes += cost;
        page.records.push(Record {
            id: count(row.id),
            value: shape(row, &page.session),
        });
    }
    match span {
        Span::From(_) => {
            if let Some(last) = page.records.last() {
                page.end = last.id + 1;
            }
        }
        Span::Before(before) => {
            page.records.reverse();
            page.start = match page.records.first() {
                Some(first) if page.more => first.id,
                _ => 0,
            };
            if before == u64::MAX {
                page.end = page.records.last().map_or(0, |last| last.id + 1);
            }
        }
    }
    Ok(page)
}

struct Row {
    id: i64,
    role: String,
    at: f64,
    content: Option<String>,
    content_bytes: i64,
    calls: Option<String>,
    calls_bytes: i64,
    reasoning: Option<String>,
    metadata: Option<String>,
    call: Option<String>,
    tool: Option<String>,
    finish: Option<String>,
    kind: Option<String>,
    summary: bool,
    /// The message as the model was sent it, when that is not `content`: what
    /// hooks gave the model with it follows the person's words.
    sent: Option<String>,
}

impl Row {
    fn of(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            role: row.get(1)?,
            at: row.get(2)?,
            content: row.get(3)?,
            content_bytes: row.get(4)?,
            calls: row.get(5)?,
            calls_bytes: row.get(6)?,
            reasoning: row.get(7)?,
            metadata: row.get(9)?,
            call: row.get(11)?,
            tool: row.get(12)?,
            finish: row.get(13)?,
            kind: row.get(14)?,
            summary: row.get(15)?,
            sent: row.get(16)?,
        })
    }

    fn kept_bytes(&self) -> u64 {
        [
            &self.content,
            &self.calls,
            &self.reasoning,
            &self.metadata,
            &self.sent,
        ]
        .into_iter()
        .flatten()
        .map(|text| text.len() as u64)
        .sum()
    }
}

/// The prefix of a content Hermes stores as JSON: a message of several parts.
const PARTS_PREFIX: &str = "\u{0}json:";

/// A message's row as its readers take it: `role`, `timestamp` in
/// milliseconds, `content` (text, or its parts), `calls` (each `id`, `name`
/// and `input`), `call` and `tool` for a result, `finish_reason`, `kind`
/// (`display_kind`), `metadata`, `reasoning`, `summary`, `model` where the
/// whole session ran with one, `given`, the context hooks gave the model with
/// a person's message, and `cwd`. `over` names a column left out for
/// its size and `broken` one that is not the JSON it should be.
fn shape(row: Row, session: &Session) -> Value {
    let mut value = Map::new();
    let mut set = |key: &str, field: Value| {
        if !field.is_null() {
            value.insert(key.to_owned(), field);
        }
    };
    let mut broken = false;
    let mut json = |text: &str| {
        serde_json::from_str::<Value>(text).unwrap_or_else(|_| {
            broken = true;
            Value::Null
        })
    };
    let mut given: Option<String> = None;
    let mut over = Vec::new();
    if row.content.is_none() && row.content_bytes > 0 {
        over.push("content");
    }
    if row.calls.is_none() && row.calls_bytes > 0 {
        over.push("calls");
    }
    set("role", json!(row.role));
    set("timestamp", json!(milliseconds(row.at)));
    if let Some(content) = &row.content {
        set(
            "content",
            match content.strip_prefix(PARTS_PREFIX) {
                Some(parts) => {
                    let mut parts = json(parts);
                    given = take_given(&mut parts);
                    parts
                }
                None => json!(content),
            },
        );
        if let Some(sent) = &row.sent
            && let Some(after) = sent.strip_prefix(content.as_str())
        {
            given = Some(after.trim().to_owned());
        }
    }
    if row.role == "user" {
        set("given", json!(given.filter(|given| !given.is_empty())));
    }
    let calls = row.calls.as_deref().map(&mut json);
    if let Some(metadata) = &row.metadata {
        set("metadata", json(metadata));
    }
    if let Some(calls) = calls {
        let read: Option<Vec<Value>> = calls
            .as_array()
            .and_then(|calls| calls.iter().map(call).collect());
        broken |= read.is_none();
        set("calls", json!(read));
    }
    set("call", json!(row.call));
    set("tool", json!(row.tool));
    set("finish_reason", json!(row.finish));
    set("kind", json!(row.kind));
    set("reasoning", json!(row.reasoning));
    if row.summary {
        set("summary", json!(true));
    }
    if session.one_model && row.role == "assistant" {
        set("model", json!(session.model));
    }
    set("cwd", json!(session.cwd));
    if !over.is_empty() {
        set("over", json!(over));
    }
    if broken {
        set("broken", json!(true));
    }
    Value::Object(value)
}

/// Takes out of a message's `parts` the ones a hook gave the model, which
/// Hermes adds after the person's own as one more text part each. The first
/// part is the person's whatever it says.
fn take_given(parts: &mut Value) -> Option<String> {
    let parts = parts.as_array_mut()?;
    let mut given = Vec::new();
    let mut first = true;
    parts.retain(|part| {
        let own = std::mem::take(&mut first);
        match part["text"].as_str() {
            Some(text) if !own && crate::has_injected_prefix(text) => {
                given.push(text.trim().to_owned());
                false
            }
            _ => true,
        }
    });
    Some(given.join("\n\n"))
}

/// One call of a message as `id`, `name` and `input`. Hermes hands a tool it
/// did not list to the model through its own `tool_call`, whose result is
/// written under the tool's name, so a call of one such tool is that tool's.
fn call(call: &Value) -> Option<Value> {
    let id = call["id"].as_str().or_else(|| call["call_id"].as_str())?;
    let name = call["function"]["name"].as_str()?;
    let input = match &call["function"]["arguments"] {
        Value::String(text) => {
            serde_json::from_str(text).unwrap_or_else(|_| json!({ "raw": text }))
        }
        other => other.clone(),
    };
    let (name, input) = match input["calls"].as_array().map(Vec::as_slice) {
        Some([inner]) if name == "tool_call" && inner["name"].is_string() => (
            inner["name"].as_str().unwrap_or(name).to_owned(),
            inner["arguments"].clone(),
        ),
        _ => (name.to_owned(), input),
    };
    let input = if name == QUESTION_TOOL {
        questions(input)
    } else {
        input
    };
    Some(json!({ "id": id, "name": name, "input": input }))
}

/// Hermes's own question tool.
pub(crate) const QUESTION_TOOL: &str = "clarify";

/// A question call's input in the shape every agent's question is read from
/// (`turns::native::record_questions`): Hermes writes the choices as
/// `choices` and more than one answer as `multi_select`.
fn questions(mut input: Value) -> Value {
    for question in input["questions"].as_array_mut().into_iter().flatten() {
        if let Some(fields) = question.as_object_mut() {
            for (own, common) in [("choices", "options"), ("multi_select", "multiSelect")] {
                if let Some(value) = fields.remove(own) {
                    fields.insert(common.to_owned(), value);
                }
            }
        }
    }
    input
}

/// What a tool's result says, when it is the JSON object most of Hermes's
/// tools answer with; a hint Hermes writes after the object is left out.
pub(crate) fn result(item: &Value) -> Option<Value> {
    let text = item["content"].as_str()?;
    serde_json::Deserializer::from_str(text)
        .into_iter::<Value>()
        .next()?
        .ok()
        .filter(Value::is_object)
}

/// The text a result's object ([`result`]) holds: what a command printed,
/// what a file reads, what a picture shows.
pub(crate) fn said(object: &Value) -> Option<&str> {
    ["output", "content", "analysis"]
        .iter()
        .find_map(|key| object[*key].as_str())
}

/// What a tool printed, as it printed it, for a reader of addresses: its
/// object's text, else the answer as it stands.
pub(crate) fn printed(item: &Value) -> String {
    result(item)
        .and_then(|object| said(&object).map(str::to_owned))
        .unwrap_or_else(|| text(item).into_owned())
}

/// Whether a tool's result says it failed, as Hermes's own ACP server reads
/// one (`_tool_result_failed`, `acp_adapter/tools.py`): a call that raised, a
/// `success` or `ok` that is false, an exit code that is not 0, or an `error`
/// with no `content` beside it. A command the operator refused has the last
/// two.
pub(crate) fn failed(item: &Value) -> bool {
    if item["content"]
        .as_str()
        .is_some_and(|text| text.starts_with("Error executing tool '"))
    {
        return true;
    }
    let Some(result) = result(item) else {
        return false;
    };
    let exit_code = result["exit_code"]
        .as_i64()
        .or_else(|| result["returncode"].as_i64());
    result["success"] == false
        || result["ok"] == false
        || exit_code.is_some_and(|code| code != 0)
        || (result["error"]
            .as_str()
            .is_some_and(|error| !error.is_empty())
            && result["content"].as_str().is_none_or(str::is_empty))
}

/// What a person's message holds once what Hermes wrote around it is off:
/// the words, and the files of the pictures it carried.
pub(crate) struct Words<'a> {
    pub(crate) text: &'a str,
    pub(crate) images: Vec<&'a str>,
}

/// How Hermes opens the note it writes for each picture of a message, before
/// the words, to a model that sees none.
const IMAGE_NOTES: [&str; 2] = ["[The user attached an image", "[The user sent an image"];
/// How it opens the line that names each picture, after the words, to a model
/// that sees them.
const IMAGE_LINE: &str = "[Image attached";
/// The marks around words the operator typed while the agent worked.
const STEER_OPEN: &str = "[OUT-OF-BAND USER MESSAGE";
const STEER_CLOSE: &str = "[/OUT-OF-BAND USER MESSAGE]";

/// The operator's words and pictures in `text` (`split_image_notes` and
/// `steer_marker_text` in Hermes's own source); only a `steered` message is
/// written between marks.
fn words(text: &str, steered: bool) -> Words<'_> {
    let mut rest = text;
    let mut images = Vec::new();
    while IMAGE_NOTES.iter().any(|note| rest.starts_with(note)) {
        let Some((_, named)) = rest.split_once("image_url: ") else {
            break;
        };
        let line = named.lines().next().unwrap_or(named);
        let Some(path) = line.strip_suffix(']') else {
            break;
        };
        images.push(path.strip_suffix(" ~").unwrap_or(path));
        rest = named[line.len()..].trim_start_matches('\n');
    }
    if let Some(at) = rest.find(&format!("\n\n{IMAGE_LINE}"))
        && rest[at..]
            .lines()
            .all(|line| line.is_empty() || (line.starts_with('[') && line.ends_with(']')))
    {
        images.extend(
            rest[at..]
                .lines()
                .filter(|line| line.starts_with(IMAGE_LINE))
                .filter_map(|line| line.split_once(": ")?.1.strip_suffix(']')),
        );
        rest = &rest[..at];
    }
    if steered
        && let Some((_, marked)) = rest.split_once(STEER_OPEN)
        && let Some((_, marked)) = marked.split_once(']')
        && let Some((steered, _)) = marked.split_once(STEER_CLOSE)
    {
        rest = steered.trim();
    }
    Words { text: rest, images }
}

/// A message's text: its own, or its parts' joined.
fn text(item: &Value) -> std::borrow::Cow<'_, str> {
    match &item["content"] {
        Value::String(text) => text.into(),
        parts => {
            let mut texts = Vec::new();
            crate::collect_text(Some(parts), &mut texts);
            texts.join("\n").into()
        }
    }
}

/// How the messages Hermes writes itself as the user begin, where the row
/// does not say so (`is_runtime_user_text`, `session_rules/turns.py`): a row
/// from before `presentation`, or a reminder to go on.
const OWN_MESSAGES: [&str; 6] = [
    "[System: ",
    "[System note: ",
    "[IMPORTANT: ",
    "[ASYNC DELEGATION ",
    "[Your active task list was preserved",
    "Cronjob Response: ",
];

/// The operator's message in a `user` row, and `None` for one Hermes wrote
/// itself: a notice of a background result (`presentation` `notice`, or a
/// kind of its own), a compaction's summary, a reminder to the model.
pub(crate) fn person<T>(item: &Value, read: impl FnOnce(Words<'_>) -> T) -> Option<T> {
    if item["role"] != "user" || item["summary"] == true {
        return None;
    }
    let presented = item["metadata"]["presentation"].as_str();
    let kind = item["kind"].as_str().filter(|kind| !kind.is_empty());
    if presented == Some("notice") || !matches!(kind, None | Some("steer" | "content_refused")) {
        return None;
    }
    let text = text(item);
    if presented.is_none() && OWN_MESSAGES.iter().any(|own| text.starts_with(own)) {
        return None;
    }
    Some(read(words(&text, kind == Some("steer"))))
}

/// Whether a message's own content is one no reader can take.
pub(crate) fn unreadable(item: &Value) -> bool {
    item["broken"] == true && item["content"].is_null()
}

fn left_out(item: &Value, column: &str) -> bool {
    item["over"]
        .as_array()
        .is_some_and(|over| over.iter().any(|name| name == column))
}

/// One message as a conversation event.
pub(crate) fn parse_line(item: &Value) -> LineResult {
    let at = match crate::timestamp_ms(item.get("timestamp")) {
        Ok(at) => at,
        Err(reason) => return LineResult::Skip(reason),
    };
    if item["summary"] == true {
        return LineResult::Event(
            ConversationEvent::new("system", EventKind::Injected, at, "").with_context_reset(true),
        );
    }
    let role = item["role"].as_str().unwrap_or_default();
    if left_out(item, "content") {
        return LineResult::Skip(match role {
            "tool" => SkipReason::BodyCapacity,
            _ => SkipReason::ConversationCapacity,
        });
    }
    match role {
        // `turn` counts it.
        "user" if unreadable(item) => LineResult::Ignore,
        "user" => {
            let typed = person(item, |words| {
                (words.text.trim().to_owned(), words.images.len() as u32)
            });
            let event = match typed {
                Some((text, images)) if !crate::has_injected_prefix(&text) => {
                    ConversationEvent::new("user", EventKind::Human, at, text).with_images(images)
                }
                Some((text, _)) => ConversationEvent::new("user", EventKind::Injected, at, text),
                // Only the row's own mark proves a message is Hermes's; one
                // told by how it begins could be typed.
                None => ConversationEvent::new("user", EventKind::Injected, at, text(item))
                    .with_provider_injected(
                        !item["kind"].is_null() || !item["metadata"]["presentation"].is_null(),
                    ),
            };
            match item["given"].as_str() {
                Some(given) => LineResult::Given(
                    event,
                    ConversationEvent::new("user", EventKind::Injected, at, given)
                        .with_provider_injected(true),
                ),
                None => LineResult::Event(event),
            }
        }
        // A row of a kind of its own is Hermes's word about the turn, never
        // the agent's: a turn that failed, an interruption.
        "assistant" if item["kind"].is_null() => {
            let text = text(item);
            if text.trim().is_empty() {
                return LineResult::Ignore;
            }
            LineResult::Event(ConversationEvent::new(
                "assistant",
                EventKind::Assistant,
                at,
                text,
            ))
        }
        "assistant" => LineResult::Ignore,
        "tool" => LineResult::Sightings(crate::sightings_in(&[&printed(item)], at)),
        _ => LineResult::Skip(SkipReason::MalformedRecord),
    }
}

/// What a message says of its turn: a question put to the operator, a result
/// that answers one, an interruption. The operator's message starts a turn
/// through its event; one whose words were left out for their size starts it
/// here.
pub(crate) fn turn(item: &Value) -> std::result::Result<Option<TurnMark>, SkipReason> {
    if item["broken"] == true {
        return Err(SkipReason::MalformedRecord);
    }
    match item["role"].as_str() {
        Some("user") if left_out(item, "content") => {
            Ok(person(item, |_| ()).map(|()| TurnMark::HumanTurn))
        }
        Some("assistant") if item["finish_reason"] == "interrupted" => {
            Ok(Some(TurnMark::Interrupted))
        }
        // A question could be among the calls that were left out.
        Some("assistant") if left_out(item, "calls") => Ok(Some(TurnMark::Unreadable)),
        Some("assistant") => {
            let mut asked = Vec::new();
            for call in item["calls"].as_array().into_iter().flatten() {
                if call["name"] != QUESTION_TOOL {
                    continue;
                }
                if asked.len() == crate::turns::native::TOOL_MARK_LIMIT {
                    return Err(SkipReason::UserTurnCapacity);
                }
                asked.push(ToolTurnMark::Asked {
                    call: crate::turns::native::id(call.get("id"))?
                        .ok_or(SkipReason::UserTurnInvalid)?,
                    content: crate::turns::native::question_content(&call["input"]),
                });
            }
            Ok((!asked.is_empty()).then_some(TurnMark::Tools(asked)))
        }
        Some("tool") => Ok(crate::turns::native::id(item.get("call"))?
            .map(|call| TurnMark::Tools(vec![ToolTurnMark::Answered { call }]))),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words and pictures of messages Hermes 1.1.1 wrote: one for a model
    /// that sees no picture, one for a model that does, one typed while the
    /// agent worked, and one of words alone.
    #[test]
    fn a_message_is_the_operators_words_without_what_hermes_wrote_around_them() {
        let read_as = |text: &str, steered| {
            let words = words(text, steered);
            (words.text.to_owned(), words.images.join(" "))
        };
        let read = |text: &str| read_as(text, false);
        let own = |text: &str, images: &str| (text.to_owned(), images.to_owned());
        assert_eq!(
            read(
                "[The user attached an image. Here's what it contains:\n로그인 카드]\n\
                 [If you need a closer look, use vision_analyze with image_url: /work/app/mock.png]\
                 \n\n이대로 만들어 줘\n둘째 줄"
            ),
            own("이대로 만들어 줘\n둘째 줄", "/work/app/mock.png")
        );
        assert_eq!(
            read("그림과 함께\n\n[Image attached at: /home/u/.hermes/upload.png]\n[screenshot]"),
            own("그림과 함께", "/home/u/.hermes/upload.png")
        );
        let steered = "[OUT-OF-BAND USER MESSAGE — a direct message from the user, delivered once \
                       at this position; not tool output and not a new delivery when replayed \
                       from conversation history]\n이름도 봐 줘\n[/OUT-OF-BAND USER MESSAGE]";
        assert_eq!(read_as(steered, true), own("이름도 봐 줘", ""));
        assert_eq!(read(steered), own(steered, ""), "marks the operator quoted");
        let plain = "[대괄호]로 시작하는 말\n\n[Image attached 라는 말]은 그대로";
        assert_eq!(read(plain), own(plain, ""));
    }

    const BRANCHED: &str = "local-e2f14f736a54e5d9a73b7843297068ecf7976aaab4c329cbb98579314138d38e";

    /// The operator's sessions as a listing names them: none of a subagent's,
    /// the newest first, since the time asked for, and past the sessions a
    /// listing looks at the newest are still answered.
    #[test]
    fn a_listing_names_the_operators_newest_sessions_however_many_the_account_keeps() {
        let home = tempfile::tempdir().unwrap();
        let folder = hide_platform::fs::identity::canonical(home.path()).unwrap();
        let database = folder.join("state.db");
        assert!(worked_folders(&database, 0).unwrap().is_empty());
        assert!(!keeps(&database, "local-a").unwrap());
        let checkout = hide_platform::path::to_wire(&folder).unwrap();
        let gateway = Connection::open(&database).unwrap();
        gateway
            .execute_batch(
                &include_str!("../tests/fixtures/adapters/hermes-1.1.1/state.sql")
                    .replace("/work/app", &checkout),
            )
            .unwrap();
        // The newest session names no folder, so it worked in none.
        let worked = |since| {
            worked_folders(&database, since)
                .unwrap()
                .into_iter()
                .map(|(_, at)| at)
                .collect::<Vec<_>>()
        };
        assert_eq!(worked(0), [1_798_269_520_666, 1_798_269_484_996]);
        assert_eq!(worked(1_798_269_500_000), [1_798_269_520_666]);

        // Subagents fill what a listing looks at, but for its last two
        // places: the session that names no folder and the branched one.
        let newest = || newest_in(&database, folder.to_str().unwrap()).unwrap();
        let ran = |from: i64, to: i64| {
            gateway
                .execute(
                    "WITH RECURSIVE n(i) AS (SELECT ?1 UNION ALL SELECT i + 1 FROM n WHERE i < ?2) \
                     INSERT INTO sessions (id, source, created_source, model_config, started_at, cwd) \
                     SELECT 'sub-' || i, 'subagent', 'subagent', '{}', 1900000000 + i, ?3 FROM n",
                    params![from, to, checkout],
                )
                .unwrap()
        };
        ran(1, LISTED_ROWS - 2);
        assert_eq!(newest().as_deref(), Some(BRANCHED));
        ran(LISTED_ROWS - 1, LISTED_ROWS - 1);
        assert_eq!(newest(), None, "older than the sessions a listing looks at");
        assert!(worked(0).is_empty());
        assert!(
            read_session(&database.join(BRANCHED)).is_ok(),
            "named, it answers"
        );
    }
}

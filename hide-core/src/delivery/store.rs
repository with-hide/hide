//! The delivery ledger at rest (PRD letters-missions-simplify D-22, D-31):
//! one SQLite file in the state folder, `delivery.sqlite3`
//! (`hide_kit::layout::delivery_store`), opened the way the link record is
//! (`links::store`): WAL, `secure_delete`, a page cap and a schema version.
//!
//! The core decides on the ledger in memory, as it did when the ledger was
//! one JSON file; this file only keeps it. Each letter, agent registration
//! and spawn record is a row of its own table, the record's JSON encoding
//! keyed by its number in the ledger's one id sequence, so rows read back in
//! the order they were made. The rest of the ledger (its next id, watches,
//! identity waits and declared turns, each bounded by the
//! records) is one row. What each registered agent saw of its status cells
//! (`Ledger::status_seen`) is a row of its own per agent, in the `seen`
//! table. That table is additive: every open makes it when it is missing
//! ([`ADDITIVE`]) and the schema version stays 1, so a build that does not
//! know it opens the file as before and leaves the table alone. A write is
//! the rows that changed between the ledger
//! the file holds and the one to keep, in one transaction
//! ([`LedgerStore::write`]): a sent letter is one new row, not a new file.
//!
//! What the file may hold is decided in memory too: the ledger keeps within
//! [`FILE_LIMIT`] by dropping finished records oldest first
//! (`coordination::room::for_size`). The page cap ([`STORE_PAGE_LIMIT`]) sits
//! above everything that rule lets through, so it only stops a write the rule
//! did not bound; that write fails as any other failed write does.
//!
//! The first open of a folder an older build wrote imports its
//! `delivery-ledger.json` in the transaction that makes the tables (D-08,
//! D-20): a start cut short before it commits imports again, and the old file
//! is only ever read, so an older build started on the same folder finds the
//! ledger as it was before the update (B27). A file whose rest row lacks the
//! `addressed` mark, which a build before letters named their registrations
//! (1.2.11) wrote, has its letters addressed in one transaction at its first
//! open (`upgrade`, PRD letters-missions-simplify B25), as the ledger an
//! import reads has.
//!
//! Going back to that build still opens the file: the version stays 1, every
//! field this build adds is one it ignores and every field it dropped one
//! that build defaults, and a letter's row spells its state in that build's
//! words (`Row::encode` of a letter). That build drops the mark when it
//! writes the rest row again, so the letters it wrote are addressed at the
//! next update. A file that fails its integrity check, or that a newer build
//! made, is refused and kept as it is, never made again by guess: the core
//! then refuses every letter until it is fixed, as it did for a JSON file it
//! could not read.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, ErrorCode, TransactionBehavior, params};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::ledger::{CoreStart, Ledger, Letter, SaveError, State, StoreFailure};
use super::owed_notices::OwedNotices;
use super::watch::Watch;
use super::{FILE_LIMIT, LETTER_LIMIT};
use crate::coordination::human_turn::HumanTurn;
use crate::coordination::identity_wait::IdentityWait;
use crate::coordination::{AGENT_LIMIT, AgentRecord, SPAWN_LIMIT, SpawnRecord};

/// The tables this build makes and reads. A file of a higher version was
/// made by a newer build and is refused. A table a build adds that an older
/// one may ignore is made at open ([`ADDITIVE`]) without raising it, so
/// going back to that older build still reads the ledger.
pub const SCHEMA_VERSION: i64 = 1;

const PAGE_BYTES: usize = 4_096;

/// The pages the file may take: every byte the in-memory limit lets the
/// records encode to, plus one page for each record a row can hold at worst
/// (a row a little past a page leaves most of its last page empty), twice
/// over for the tables' inner pages and the pages a write frees for the next.
pub const STORE_PAGE_LIMIT: u32 =
    (2 * (FILE_LIMIT / PAGE_BYTES + LETTER_LIMIT + 2 * AGENT_LIMIT + SPAWN_LIMIT + 1)) as u32;

/// How much of the write-ahead log is kept after a checkpoint: the import of
/// a large ledger writes one long transaction, and its log would otherwise
/// stay that long.
const LOG_KEPT_BYTES: usize = 4 * 1_024 * 1_024;

/// Every commit is on the disk before the core answers for it: a letter
/// answered as sent was kept (B29). This crate's own tests stop no machine,
/// so theirs is not waited for: on a loaded runner that wait alone outlived
/// the time a caller gives the store (#3611, #3612, #3613).
const SYNCHRONOUS: &str = if cfg!(test) { "OFF" } else { "FULL" };

const SCHEMA: &str = "\
    CREATE TABLE ledger (only INTEGER PRIMARY KEY CHECK (only = 1), body TEXT NOT NULL);\
    CREATE TABLE letters (seq INTEGER PRIMARY KEY, id TEXT NOT NULL, body TEXT NOT NULL);\
    CREATE TABLE agents (seq INTEGER PRIMARY KEY, id TEXT NOT NULL, body TEXT NOT NULL);\
    CREATE TABLE spawns (seq INTEGER PRIMARY KEY, id TEXT NOT NULL, body TEXT NOT NULL);";

/// Tables an older build of the same schema version does not know and
/// ignores, made at every open when missing: what each agent saw of its
/// status cells, one row per registration (`Ledger::status_seen`).
const ADDITIVE: &str =
    "CREATE TABLE IF NOT EXISTS seen (recipient TEXT PRIMARY KEY, body TEXT NOT NULL);";

/// How an open found the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opened {
    /// The file held this build's tables.
    Existing,
    /// The file was made, holding what `delivery-ledger.json` held.
    Imported,
    /// The file was made empty: there was no `delivery-ledger.json`.
    Fresh,
    /// The file held tables a build before this one wrote, whose letters
    /// were addressed in it (`upgrade`).
    Upgraded,
}

/// The writer's connection to the ledger's file. One per open; the core's
/// store thread holds one for as long as it runs (`delivery::worker`).
pub struct LedgerStore {
    connection: Connection,
}

impl LedgerStore {
    /// Opens the file at `path`, making it, private, when it is not there,
    /// and answers the ledger it holds. A file without this build's tables
    /// gets them in one transaction with what `delivery-ledger.json` beside
    /// it holds, which is read and never written; one an earlier build wrote
    /// has its letters addressed (`upgrade`).
    pub fn open(path: &Path) -> Result<(Self, Ledger, Opened), String> {
        Self::read_open(path, true).map_err(|why| refused(path, &why))
    }

    /// Opens the file this core already kept its ledger in, or says why it
    /// cannot now, for the caller to try again. One that is gone, or holds
    /// no tables, is refused: an empty ledger made in its place would lose
    /// every letter.
    pub(super) fn reopen(path: &Path) -> Result<(Self, Ledger), String> {
        Self::read_open(path, false).map(|(store, ledger, _)| (store, ledger))
    }

    fn read_open(path: &Path, make: bool) -> Result<(Self, Ledger, Opened), String> {
        let (mut store, mut opened) = Self::open_file(path, make)?;
        if opened == Opened::Existing {
            opened = upgrade(&mut store.connection)?;
        }
        let read = read_from(&store.connection)?;
        let ledger = store
            .fill_said(read)
            .and_then(|read| store.fill_answers(read))
            .map_err(|error| error.code().to_owned())?;
        Ok((store, ledger, opened))
    }

    /// A ledger an earlier build wrote links no letter to the request it
    /// answers (`Letter::answers`): an open request whose asked agent's
    /// letter still waits for the asker is linked to it as a send of this
    /// build would have linked them (`mailbox::link_answers`), and written
    /// at once, so the letter rings and wakes as the answer from the first
    /// pass on. The ledger cannot open until the fill is durable.
    fn fill_answers(&mut self, read: Ledger) -> Result<Ledger, SaveError> {
        let mut filled = read.clone();
        if super::mailbox::link_answers(&mut filled, super::worker::now()) {
            self.write(&read, &filled)?;
        }
        Ok(filled)
    }

    /// A ledger an earlier build wrote has no record of a child's word to
    /// its parent (`AgentRecord::said_at`): it is read from the letters the
    /// ledger holds and written at once, so a report a child already sent
    /// this turn still counts, after its letter is let go too. The ledger
    /// cannot open until the fill is durable.
    fn fill_said(&mut self, read: Ledger) -> Result<Ledger, SaveError> {
        let unsaid: std::collections::BTreeSet<String> = read
            .agents
            .iter()
            .filter(|record| record.said_at.is_none() && record.parent.is_some())
            .map(|record| record.id.clone())
            .collect();
        let mut filled = read.clone();
        crate::coordination::turn_end::said_from_letters(&mut filled, &unsaid);
        if filled != read {
            self.write(&read, &filled)?;
        }
        Ok(filled)
    }

    /// The file at `path` with this build's tables, as [`Self::open`] makes
    /// it when `make`, without reading the ledger.
    fn open_file(path: &Path, make: bool) -> Result<(Self, Opened), String> {
        let existed = path.exists();
        if !existed && !make {
            return Err("missing".to_owned());
        }
        if existed && !hide_platform::fs::private::is_private(path).unwrap_or(false) {
            return Err("not_private".to_owned());
        }
        hide_platform::fs::private::open_or_create_file(path)
            .map_err(|_| "create_failed".to_owned())?;
        let mut connection = Connection::open(path).map_err(failed)?;
        connection
            .busy_timeout(Duration::from_secs(2))
            .map_err(failed)?;
        connection
            .execute_batch(&format!(
                "PRAGMA journal_mode=WAL; PRAGMA synchronous={SYNCHRONOUS}; PRAGMA secure_delete=ON; \
                 PRAGMA max_page_count={STORE_PAGE_LIMIT}; \
                 PRAGMA journal_size_limit={LOG_KEPT_BYTES};"
            ))
            .map_err(failed)?;
        let check: String = connection
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .map_err(failed)?;
        if check != "ok" {
            return Err("corrupt".to_owned());
        }
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(failed)?;
        let opened = match version {
            SCHEMA_VERSION => Opened::Existing,
            0 if make => import(&mut connection, path)?,
            0 => return Err("empty".to_owned()),
            _ => return Err("newer".to_owned()),
        };
        connection.execute_batch(ADDITIVE).map_err(failed)?;
        Ok((Self { connection }, opened))
    }

    /// Keeps `after` in place of `before`, the ledger the file holds: the
    /// rows that differ between them, in one transaction.
    pub fn write(&mut self, before: &Ledger, after: &Ledger) -> Result<(), SaveError> {
        self.apply(&Changes::between(before, after))
    }

    /// Writes `changes` in one transaction. A failure before the commit
    /// leaves the file as it was; a failed commit may or may not have kept
    /// them, and says so ([`SaveError::uncertain`]).
    pub fn apply(&mut self, changes: &Changes<'_>) -> Result<(), SaveError> {
        if changes.is_empty() {
            return Ok(());
        }
        let refused = |error: rusqlite::Error| SaveError::Refused(StoreFailure::of(&error));
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(refused)?;
        changes.write(&transaction)?;
        transaction
            .commit()
            .map_err(|error| SaveError::Uncertain(StoreFailure::of(&error)))
    }

    /// A consistent copy of the whole file at `destination`, which must not
    /// exist yet: the writer runs in WAL mode, so the main file alone may
    /// miss committed rows.
    pub fn copy_to(&self, destination: &Path) -> Result<(), String> {
        let destination = destination.to_str().ok_or("ledger_copy_path_not_utf8")?;
        self.connection
            .execute("VACUUM INTO ?1", [destination])
            .map(|_| ())
            .map_err(|error| code(&error).to_owned())
    }
}

/// Makes this build's tables in a file that has none, holding what
/// `delivery-ledger.json` beside `path` holds, in one transaction.
fn import(connection: &mut Connection, path: &Path) -> Result<Opened, String> {
    let legacy = legacy_path(path);
    let imported = match super::ledger::read_file(&legacy) {
        Ok(ledger) => ledger,
        Err(code) => {
            crate::diagnostic!(
                json!({"component":"delivery","kind":"ledger.import_refused",
                "code":code})
            );
            return Err(code);
        }
    };
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(failed)?;
    transaction
        .execute_batch(SCHEMA)
        .and_then(|()| transaction.execute_batch(ADDITIVE))
        .map_err(failed)?;
    let mut ledger = imported.clone().unwrap_or_default();
    upgraded(&mut ledger, true);
    Changes::all(&ledger)
        .write(&transaction)
        .map_err(|error| error.code().to_owned())?;
    transaction
        .pragma_update(None, "user_version", SCHEMA_VERSION)
        .map_err(failed)?;
    transaction.commit().map_err(failed)?;
    crate::diagnostic!(json!({"component":"delivery","kind":"ledger.imported",
        "from_file":imported.is_some(),"letters":ledger.letters.len(),
        "agents":ledger.agents.len(),"spawns":ledger.spawns.len(),
        "watches":ledger.watches.len()}));
    Ok(if imported.is_some() {
        Opened::Imported
    } else {
        Opened::Fresh
    })
}

/// Addresses the letters of a file whose rest row lacks the `addressed`
/// mark to the registrations they are between (`upgraded`), and writes the
/// letters that changed and the rest row with the mark, in one transaction;
/// a file with the mark is left as it is. A start cut short before it
/// commits finds the file without the mark again.
fn upgrade(connection: &mut Connection) -> Result<Opened, String> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(failed)?;
    let rest: String = transaction
        .query_row("SELECT body FROM ledger WHERE only = 1", [], |row| {
            row.get(0)
        })
        .map_err(failed)?;
    let rest: Value = serde_json::from_str(&rest).map_err(|_| "unreadable".to_owned())?;
    if rest["addressed"] == true {
        return Ok(Opened::Existing);
    }
    let before = read_records(&transaction)?;
    let mut ledger = before.clone();
    upgraded(&mut ledger, false);
    let mut changes = Changes::between(&before, &ledger);
    changes.rest = Some(split(&ledger).0);
    changes
        .write(&transaction)
        .map_err(|error| error.code().to_owned())?;
    transaction.commit().map_err(failed)?;
    Ok(Opened::Upgraded)
}

/// Addresses the letters of a ledger an earlier build kept, in its JSON file
/// (`imported`) or its tables, as this build does
/// (`Ledger::address_letters`), and says so.
fn upgraded(ledger: &mut Ledger, imported: bool) {
    let addressed = ledger.address_letters(crate::runtime::hide_notice, super::worker::now());
    crate::diagnostic!(json!({"component":"delivery","kind":"ledger.upgraded",
        "imported":imported,"letters":ledger.letters.len(),
        "no_recipient":addressed.no_recipient,"expired":addressed.expired}));
}

/// `ledger`, an earlier build's, as an import or an upgrade keeps it: its
/// letters addressed (`Ledger::address_letters`) and its waiting requests
/// linked to their answers (`LedgerStore::fill_answers`), each it ended
/// finished at the time `kept`, the store's, gives it, which the start's
/// clock set.
#[cfg(test)]
pub(crate) fn as_upgraded(mut ledger: Ledger, kept: &Ledger) -> Ledger {
    ledger.address_letters(crate::runtime::hide_notice, 0);
    super::mailbox::link_answers(&mut ledger, 0);
    for (letter, kept) in ledger.letters.iter_mut().zip(&kept.letters) {
        if letter.finished_at_unix_ms == Some(0) {
            letter.finished_at_unix_ms = kept.finished_at_unix_ms;
        }
    }
    ledger
}

/// `delivery-ledger.json` beside the store at `path`: where builds before it
/// kept the ledger.
pub fn legacy_path(path: &Path) -> PathBuf {
    hide_kit::layout::delivery_ledger(path.parent().unwrap_or(Path::new(".")))
}

/// The ledger `connection` holds, under the rules the core starts with: this
/// build's tables, records within the size the core keeps, and a valid
/// ledger.
pub fn read_from(connection: &Connection) -> Result<Ledger, String> {
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|_| "ledger_unavailable".to_owned())?;
    if version != SCHEMA_VERSION {
        return Err("ledger_unavailable".into());
    }
    read_records(connection)
}

/// The ledger `connection`'s tables hold, whichever version wrote them, under
/// the rules [`read_from`] reads them by.
fn read_records(connection: &Connection) -> Result<Ledger, String> {
    let unavailable = |_| "ledger_unavailable".to_owned();
    // A file this store wrote holds no more than the limit the core keeps
    // its ledger within; one that does was not, and is not read into memory.
    // Counted in bytes, as the limit is: `length` of text counts characters.
    let stored: i64 = connection
        .query_row(
            "SELECT (SELECT coalesce(sum(length(CAST(body AS BLOB))), 0) FROM ledger) \
             + (SELECT coalesce(sum(length(CAST(body AS BLOB))), 0) FROM letters) \
             + (SELECT coalesce(sum(length(CAST(body AS BLOB))), 0) FROM agents) \
             + (SELECT coalesce(sum(length(CAST(body AS BLOB))), 0) FROM spawns)",
            [],
            |row| row.get(0),
        )
        .map_err(unavailable)?;
    let seen = seen_rows(connection)?;
    let seen_bytes: usize = seen
        .values()
        .map(|subjects| serde_json::to_string(subjects).map_or(0, |body| body.len()))
        .sum();
    if stored as usize + seen_bytes > FILE_LIMIT {
        return Err("ledger_unavailable".into());
    }
    let rest: String = connection
        .query_row("SELECT body FROM ledger WHERE only = 1", [], |row| {
            row.get(0)
        })
        .map_err(unavailable)?;
    let rest: Rest = serde_json::from_str(&rest).map_err(|_| "ledger_unavailable")?;
    let mut ledger = rest.with(rows(connection)?, rows(connection)?, rows(connection)?);
    ledger.status_seen = seen;
    ledger.validate().map_err(|_| "ledger_unavailable")?;
    Ok(ledger)
}

/// What each agent saw, from the `seen` table: one row per registration;
/// none in a file whose writer did not know the table.
fn seen_rows(connection: &Connection) -> Result<BTreeMap<String, BTreeMap<String, u64>>, String> {
    let unavailable = |_| "ledger_unavailable".to_owned();
    let present: bool = connection
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'seen')",
            [],
            |row| row.get(0),
        )
        .map_err(unavailable)?;
    if !present {
        return Ok(BTreeMap::new());
    }
    let mut statement = connection
        .prepare("SELECT recipient, body FROM seen")
        .map_err(unavailable)?;
    let mut read = statement.query([]).map_err(unavailable)?;
    let mut seen = BTreeMap::new();
    while let Some(row) = read.next().map_err(unavailable)? {
        let recipient: String = row.get(0).map_err(unavailable)?;
        let body: String = row.get(1).map_err(unavailable)?;
        let subjects: BTreeMap<String, u64> =
            serde_json::from_str(&body).map_err(|_| "ledger_unavailable")?;
        seen.insert(recipient, subjects);
    }
    Ok(seen)
}

/// Every row of `T`'s table, in the order its records were made.
fn rows<T: Row>(connection: &Connection) -> Result<Vec<T>, String> {
    let unavailable = |_| "ledger_unavailable".to_owned();
    let mut statement = connection
        .prepare(&format!(
            "SELECT seq, id, body FROM {} ORDER BY seq",
            T::TABLE
        ))
        .map_err(unavailable)?;
    let mut read = statement.query([]).map_err(unavailable)?;
    let mut records = Vec::new();
    while let Some(row) = read.next().map_err(unavailable)? {
        let seq: i64 = row.get(0).map_err(unavailable)?;
        let id: String = row.get(1).map_err(unavailable)?;
        let body: String = row.get(2).map_err(unavailable)?;
        let record = T::decode(&body).map_err(|_| "ledger_unavailable")?;
        // A row is the record its key names.
        if record.id() != id || sequence(&id) != Some(seq) {
            return Err("ledger_unavailable".into());
        }
        records.push(record);
    }
    Ok(records)
}

/// The ledger the store at `path` holds, in the shape its JSON file had,
/// which a device's renaming rewrites through the paths
/// `node_migration::KEYS` names; `None` when the folder holds no ledger at
/// all. A folder an older build wrote is imported first, as a start would.
/// Each record is read as its row holds it, not as the core would load it:
/// a rewrite changes keys and keeps everything else.
pub fn read_value(path: &Path) -> Result<Option<Value>, String> {
    if !path.exists() && !legacy_path(path).exists() {
        return Ok(None);
    }
    let (store, _) = LedgerStore::open_file(path, true)?;
    let unreadable = |_| "ledger_unavailable".to_owned();
    let rest: String = store
        .connection
        .query_row("SELECT body FROM ledger WHERE only = 1", [], |row| {
            row.get(0)
        })
        .map_err(unreadable)?;
    let mut value: Value = serde_json::from_str(&rest).map_err(|_| "ledger_unavailable")?;
    let object = value.as_object_mut().ok_or("ledger_unavailable")?;
    for table in TABLES {
        let rows = raw_rows(&store.connection, table)?;
        object.insert(table.into(), Value::Array(rows.into_values().collect()));
    }
    Ok(Some(value))
}

/// Keeps `value`, a ledger in its JSON file's shape that [`read_value`]
/// gave and a rewrite changed, in the store at `path`: the rows that
/// differ, in one transaction. Each record is keyed by its `id`.
pub fn write_value(path: &Path, value: &Value) -> Result<(), String> {
    let unavailable = |_| "ledger_unavailable".to_owned();
    let mut rest = value.as_object().ok_or("ledger_unavailable")?.clone();
    let mut tables = Vec::new();
    for table in TABLES {
        let records = match rest.remove(table) {
            Some(Value::Array(records)) => records,
            None => Vec::new(),
            Some(_) => return Err("ledger_unavailable".into()),
        };
        let mut keyed = BTreeMap::new();
        for record in records {
            let seq = record
                .get("id")
                .and_then(Value::as_str)
                .and_then(sequence)
                .ok_or("ledger_unavailable")?;
            if keyed.insert(seq, record).is_some() {
                return Err("ledger_unavailable".into());
            }
        }
        tables.push((table, keyed));
    }
    let (mut store, _) = LedgerStore::open_file(path, true)?;
    let transaction = store
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(unavailable)?;
    for (table, keyed) in tables {
        let held = raw_rows(&transaction, table)?;
        for seq in held.keys().filter(|seq| !keyed.contains_key(seq)) {
            transaction
                .execute(&format!("DELETE FROM {table} WHERE seq = ?1"), [seq])
                .map_err(unavailable)?;
        }
        for (seq, record) in keyed
            .iter()
            .filter(|(seq, record)| held.get(seq) != Some(record))
        {
            let id = record["id"].as_str().ok_or("ledger_unavailable")?;
            transaction
                .execute(
                    &format!(
                        "INSERT INTO {table} (seq, id, body) VALUES (?1, ?2, ?3) \
                         ON CONFLICT(seq) DO UPDATE SET id = excluded.id, body = excluded.body"
                    ),
                    params![seq, id, record.to_string()],
                )
                .map_err(unavailable)?;
        }
    }
    transaction
        .execute(
            "INSERT INTO ledger (only, body) VALUES (1, ?1) \
             ON CONFLICT(only) DO UPDATE SET body = excluded.body",
            [Value::Object(rest).to_string()],
        )
        .map_err(unavailable)?;
    transaction.commit().map_err(unavailable)
}

/// Copies the store at `path` to `destination`, which must not exist yet,
/// with every committed row, whatever its records hold: a migration keeps
/// the original so before it rewrites it.
pub fn copy(path: &Path, destination: &Path) -> Result<(), String> {
    LedgerStore::open_file(path, true)?.0.copy_to(destination)
}

/// The tables of records, by the name of the ledger's list each holds.
const TABLES: [&str; 3] = ["letters", "agents", "spawns"];

/// Every row of `table` as its JSON value, by its sequence number.
fn raw_rows(connection: &Connection, table: &str) -> Result<BTreeMap<i64, Value>, String> {
    let unavailable = |_| "ledger_unavailable".to_owned();
    let mut statement = connection
        .prepare(&format!("SELECT seq, body FROM {table}"))
        .map_err(unavailable)?;
    let mut read = statement.query([]).map_err(unavailable)?;
    let mut rows = BTreeMap::new();
    while let Some(row) = read.next().map_err(unavailable)? {
        let seq: i64 = row.get(0).map_err(unavailable)?;
        let body: String = row.get(1).map_err(unavailable)?;
        rows.insert(
            seq,
            serde_json::from_str(&body).map_err(|_| "ledger_unavailable")?,
        );
    }
    Ok(rows)
}

/// The ledger the store at `path` holds; a folder an older build wrote is
/// imported first, as a start would.
pub fn load(path: &Path) -> Result<Ledger, String> {
    LedgerStore::open(path).map(|(_, ledger, _)| ledger)
}

/// Keeps `ledger` in the store at `path` in place of what it holds.
pub fn save(path: &Path, ledger: &Ledger) -> Result<(), SaveError> {
    ledger.check().map_err(SaveError::Validation)?;
    let (mut store, before, _) = LedgerStore::open(path).map_err(SaveError::Validation)?;
    store.write(&before, ledger)
}

/// A record kept as a row of its own table.
trait Row: Serialize + DeserializeOwned + PartialEq {
    const TABLE: &'static str;
    fn id(&self) -> &str;

    /// The record as its row's body spells it.
    fn encode(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }

    fn decode(body: &str) -> serde_json::Result<Self> {
        serde_json::from_str(body)
    }
}

/// The field of a letter's row that names an end the build before the four
/// ends (1.2.11) has no word for.
const END: &str = "end";

impl Row for Letter {
    const TABLE: &'static str = "letters";
    fn id(&self) -> &str {
        &self.id
    }

    /// A letter whose end the build before the four ends has no word for is
    /// spelled in its words, so going back to it still reads the ledger
    /// (`Ledger::validate` there refuses a state it does not know):
    /// `superseded` as `cancelled` and `no_recipient` as `undelivered`, each
    /// a letter that waits for nothing, with `end` naming the end for this
    /// build.
    fn encode(&self) -> serde_json::Result<String> {
        let older = match self.state {
            State::Superseded => "cancelled",
            State::NoRecipient => "undelivered",
            _ => return serde_json::to_string(self),
        };
        let mut row = serde_json::to_value(self)?;
        let end = std::mem::replace(&mut row["state"], older.into());
        row[END] = end;
        serde_json::to_string(&row)
    }

    fn decode(body: &str) -> serde_json::Result<Self> {
        let mut row: Value = serde_json::from_str(body)?;
        if let Some(end) = row.as_object_mut().and_then(|row| row.remove(END)) {
            row["state"] = end;
        }
        serde_json::from_value(row)
    }
}

impl Row for AgentRecord {
    const TABLE: &'static str = "agents";
    fn id(&self) -> &str {
        &self.id
    }
}

impl Row for SpawnRecord {
    const TABLE: &'static str = "spawns";
    fn id(&self) -> &str {
        &self.id
    }
}

/// A record's number in the ledger's one id sequence, which `Ledger::validate`
/// holds unique across letters, watches, registrations and spawns.
fn sequence(id: &str) -> Option<i64> {
    id.split_once('-')?.1.parse().ok()
}

/// The ledger but its records: its one row.
#[derive(Deserialize)]
struct Rest {
    version: u32,
    next_id: u64,
    watches: Vec<Watch>,
    #[serde(default)]
    identity_waits: Vec<IdentityWait>,
    #[serde(default)]
    spawn_placement_revision: u64,
    #[serde(default)]
    human_turns: BTreeMap<String, HumanTurn>,
    #[serde(default)]
    core_starts: Vec<CoreStart>,
    #[serde(default)]
    owed_notices: OwedNotices,
}

impl Rest {
    /// The ledger of this row and these records. Every field is named, so a
    /// field added to the ledger is not left out of the file unnoticed.
    fn with(
        self,
        letters: Vec<Letter>,
        agents: Vec<AgentRecord>,
        spawns: Vec<SpawnRecord>,
    ) -> Ledger {
        let Self {
            version,
            next_id,
            watches,
            identity_waits,
            spawn_placement_revision,
            human_turns,
            core_starts,
            owed_notices,
        } = self;
        Ledger {
            version,
            next_id,
            letters,
            watches,
            agents,
            spawns,
            identity_waits,
            spawn_placement_revision,
            human_turns,
            core_starts,
            // The `seen` table's, read beside the row (`seen_rows`).
            status_seen: BTreeMap::new(),
            owed_notices,
        }
    }
}

/// The ledger's one row as it is written: [`Rest`], borrowed.
#[derive(Serialize, PartialEq)]
struct RestRef<'a> {
    version: u32,
    next_id: u64,
    watches: &'a [Watch],
    identity_waits: &'a [IdentityWait],
    spawn_placement_revision: u64,
    human_turns: &'a BTreeMap<String, HumanTurn>,
    /// Left out while there are none, so a build before the starts on other
    /// cores reads the row as it always did.
    #[serde(skip_serializing_if = "<[CoreStart]>::is_empty")]
    core_starts: &'a [CoreStart],
    /// Left out while there is none, as `core_starts` is.
    #[serde(skip_serializing_if = "OwedNotices::is_empty")]
    owed_notices: &'a OwedNotices,
    /// Always true: the ledger's letters name the registrations they are
    /// between. A build before this one drops the mark when it writes the
    /// row again, and `upgrade` addresses its letters at the next open.
    addressed: bool,
}

/// `ledger` as its one row and its three tables' records. Every field is
/// named, so a field added to the ledger fails to build until it is kept.
#[allow(clippy::type_complexity)]
fn split(
    ledger: &Ledger,
) -> (
    RestRef<'_>,
    &[Letter],
    &[AgentRecord],
    &[SpawnRecord],
    &BTreeMap<String, BTreeMap<String, u64>>,
) {
    let Ledger {
        version,
        next_id,
        letters,
        watches,
        agents,
        spawns,
        identity_waits,
        spawn_placement_revision,
        human_turns,
        core_starts,
        status_seen,
        owed_notices,
    } = ledger;
    (
        RestRef {
            version: *version,
            next_id: *next_id,
            watches,
            identity_waits,
            spawn_placement_revision: *spawn_placement_revision,
            human_turns,
            core_starts,
            owed_notices,
            addressed: true,
        },
        letters,
        agents,
        spawns,
        status_seen,
    )
}

/// The rows of one table a write puts or takes away.
struct Rows<'a, T> {
    put: Vec<&'a T>,
    gone: Vec<&'a str>,
}

impl<'a, T: Row> Rows<'a, T> {
    /// Each record of `after` that `before` does not hold as it is, and each
    /// of `before` that `after` no longer holds, by id.
    fn between(before: &'a [T], after: &'a [T]) -> Self {
        let held: HashMap<&str, &T> = before.iter().map(|record| (record.id(), record)).collect();
        let kept: HashSet<&str> = after.iter().map(Row::id).collect();
        Self {
            put: after
                .iter()
                .filter(|record| held.get(record.id()) != Some(record))
                .collect(),
            gone: before
                .iter()
                .map(Row::id)
                .filter(|id| !kept.contains(id))
                .collect(),
        }
    }

    fn all(records: &'a [T]) -> Self {
        Self {
            put: records.iter().collect(),
            gone: Vec::new(),
        }
    }

    fn write(&self, transaction: &rusqlite::Transaction<'_>) -> Result<(), SaveError> {
        let refused = |error: rusqlite::Error| SaveError::Refused(StoreFailure::of(&error));
        let unencodable = || SaveError::Validation("ledger_unavailable".into());
        if !self.gone.is_empty() {
            let mut delete = transaction
                .prepare_cached(&format!("DELETE FROM {} WHERE seq = ?1", T::TABLE))
                .map_err(refused)?;
            for id in &self.gone {
                delete
                    .execute([sequence(id).ok_or_else(unencodable)?])
                    .map_err(refused)?;
            }
        }
        if !self.put.is_empty() {
            let mut put = transaction
                .prepare_cached(&format!(
                    "INSERT INTO {} (seq, id, body) VALUES (?1, ?2, ?3) \
                     ON CONFLICT(seq) DO UPDATE SET id = excluded.id, body = excluded.body",
                    T::TABLE
                ))
                .map_err(refused)?;
            for record in &self.put {
                let body = record.encode().map_err(|_| unencodable())?;
                put.execute(params![
                    sequence(record.id()).ok_or_else(unencodable)?,
                    record.id(),
                    body
                ])
                .map_err(refused)?;
            }
        }
        Ok(())
    }

    fn ids(&self) -> impl Iterator<Item = &str> {
        self.put
            .iter()
            .map(|record| record.id())
            .chain(self.gone.iter().copied())
    }
}

/// What one write changes: the rows of each table, and the ledger's one
/// row when it moved.
pub struct Changes<'a> {
    letters: Rows<'a, Letter>,
    agents: Rows<'a, AgentRecord>,
    spawns: Rows<'a, SpawnRecord>,
    rest: Option<RestRef<'a>>,
    /// The `seen` rows to put, by registration, and the ones to take away.
    seen_put: Vec<(&'a str, &'a BTreeMap<String, u64>)>,
    seen_gone: Vec<&'a str>,
}

impl<'a> Changes<'a> {
    /// The rows that keep `after` in a file holding `before`.
    pub fn between(before: &'a Ledger, after: &'a Ledger) -> Self {
        let (rest_before, letters_before, agents_before, spawns_before, seen_before) =
            split(before);
        let (rest, letters, agents, spawns, seen) = split(after);
        Self {
            letters: Rows::between(letters_before, letters),
            agents: Rows::between(agents_before, agents),
            spawns: Rows::between(spawns_before, spawns),
            rest: (rest != rest_before).then_some(rest),
            seen_put: seen
                .iter()
                .filter(|(recipient, subjects)| seen_before.get(*recipient) != Some(subjects))
                .map(|(recipient, subjects)| (recipient.as_str(), subjects))
                .collect(),
            seen_gone: seen_before
                .keys()
                .filter(|recipient| !seen.contains_key(*recipient))
                .map(String::as_str)
                .collect(),
        }
    }

    /// Every row of `ledger`, for a file that holds none.
    fn all(ledger: &'a Ledger) -> Self {
        let (rest, letters, agents, spawns, seen) = split(ledger);
        Self {
            letters: Rows::all(letters),
            agents: Rows::all(agents),
            spawns: Rows::all(spawns),
            rest: Some(rest),
            seen_put: seen
                .iter()
                .map(|(recipient, subjects)| (recipient.as_str(), subjects))
                .collect(),
            seen_gone: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.rest.is_none()
            && self.seen_put.is_empty()
            && self.seen_gone.is_empty()
            && [
                self.letters.put.len() + self.letters.gone.len(),
                self.agents.put.len() + self.agents.gone.len(),
                self.spawns.put.len() + self.spawns.gone.len(),
            ]
            .iter()
            .all(|count| *count == 0)
    }

    fn write(&self, transaction: &rusqlite::Transaction<'_>) -> Result<(), SaveError> {
        self.letters.write(transaction)?;
        self.agents.write(transaction)?;
        self.spawns.write(transaction)?;
        let refused = |error: rusqlite::Error| SaveError::Refused(StoreFailure::of(&error));
        for recipient in &self.seen_gone {
            transaction
                .execute("DELETE FROM seen WHERE recipient = ?1", [recipient])
                .map_err(refused)?;
        }
        for (recipient, subjects) in &self.seen_put {
            let body = serde_json::to_string(subjects)
                .map_err(|_| SaveError::Validation("ledger_unavailable".into()))?;
            transaction
                .execute(
                    "INSERT INTO seen (recipient, body) VALUES (?1, ?2) \
                     ON CONFLICT(recipient) DO UPDATE SET body = excluded.body",
                    params![recipient, body],
                )
                .map_err(refused)?;
        }
        if let Some(rest) = &self.rest {
            let body = serde_json::to_string(rest)
                .map_err(|_| SaveError::Validation("ledger_unavailable".into()))?;
            transaction
                .execute(
                    "INSERT INTO ledger (only, body) VALUES (1, ?1) \
                     ON CONFLICT(only) DO UPDATE SET body = excluded.body",
                    [body],
                )
                .map_err(|error| SaveError::Refused(StoreFailure::of(&error)))?;
        }
        Ok(())
    }

    /// What a failed write would have changed, for its diagnostic (B29):
    /// the ids of the records it would have put or taken away, the first
    /// [`NAMED`] of each table, and how many of each there were.
    pub fn diagnostic(&self) -> Value {
        const NAMED: usize = 16;
        let table = |ids: Vec<&str>| json!({"count": ids.len(), "ids": ids.iter().take(NAMED).collect::<Vec<_>>()});
        json!({
            "letters": table(self.letters.ids().collect()),
            "agents": table(self.agents.ids().collect()),
            "spawns": table(self.spawns.ids().collect()),
            "ledger_row": self.rest.is_some(),
            "seen_rows": self.seen_put.len() + self.seen_gone.len(),
        })
    }
}

/// A failure's code for a log: SQLite's own kind, never a path or content.
pub(crate) fn code(error: &rusqlite::Error) -> &'static str {
    match error.sqlite_error_code() {
        Some(ErrorCode::DiskFull) => "full",
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => "busy",
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => "corrupt",
        Some(ErrorCode::ReadOnly | ErrorCode::PermissionDenied | ErrorCode::CannotOpen) => {
            "cannot_write"
        }
        Some(ErrorCode::SystemIoFailure) => "io",
        _ => "failed",
    }
}

/// Logs why the store at `path` could not be opened and answers the code
/// the core refuses delivery with.
fn refused(path: &Path, why: &str) -> String {
    crate::diagnostic!(json!({"component":"delivery","kind":"ledger.store_refused",
        "file":path.file_name().map(|name| name.to_string_lossy().into_owned()),"why":why}));
    "ledger_unavailable".into()
}

fn failed(error: rusqlite::Error) -> String {
    code(&error).to_owned()
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;
    use crate::delivery::{Actor, Command, ledger, mailbox};

    /// A private state folder, as the core keeps one.
    fn state() -> (tempfile::TempDir, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join("state");
        hide_platform::fs::private::create_dir_all(&state).unwrap();
        (root, state)
    }

    /// `delivery-ledger.json` in `state` holding `bytes`, private as the
    /// builds before the store wrote it.
    fn old_file(state: &Path, bytes: &[u8]) -> PathBuf {
        let path = hide_kit::layout::delivery_ledger(state);
        hide_platform::fs::private::create_new_file(&path)
            .unwrap()
            .write_all(bytes)
            .unwrap();
        path
    }

    fn actor(pane: &str) -> Actor {
        Actor {
            pane_id: pane.into(),
            name: pane.into(),
            kind: "claude".into(),
            device_id: "node".into(),
            session: Some(format!("{pane}-session")),
        }
    }

    fn send(ledger: &mut Ledger, intent: &str, body: &str, now: u64) -> String {
        mailbox::send(
            ledger,
            &actor("w1:p1"),
            &actor("w1:p2"),
            intent,
            body,
            "report",
            None,
            now,
        )
        .unwrap()
        .id
    }

    /// B25: a store the build before this one wrote, its letters addressed
    /// to agents and its rest row keeping the machines' clocks, has its
    /// letters addressed in one transaction at its first open: each letter
    /// names the registrations it is between; a pending letter to an agent
    /// whose registration lives keeps waiting for it, one to an agent with
    /// none ends with no recipient, a pending notice Hide wrote ends expired,
    /// and a letter Hide handed for work keeps waiting. A letter that build
    /// left undelivered reads as expired. The next open finds the letters
    /// addressed and changes nothing.
    #[test]
    fn a_store_the_build_before_wrote_has_its_letters_addressed_once() {
        let (_root, state) = state();
        let path = hide_kit::layout::delivery_store(&state);
        let session = |name: &str| crate::engine::tokens::session_digest(name);
        let agent = |id: &str, pane: &str, ended: bool| {
            json!({
                "id": id, "name": format!("{pane}-agent"), "machine": "node",
                "host_scope": "/tmp/engine.sock", "native_machine": "node",
                "session": format!("{pane}-native"), "instance": pane, "pane": pane,
                "parent": null, "origin": null, "project": null,
                "actor": {"pane_id": pane, "name": pane, "kind": "claude",
                          "device_id": "node", "session": session(&format!("{pane}-native"))},
                "ended": ended, "forked": false,
            })
        };
        let mut ledger = Ledger {
            agents: vec![
                serde_json::from_value(agent("agent-1", "w1:p2", false)).unwrap(),
                serde_json::from_value(agent("agent-2", "w1:p3", true)).unwrap(),
            ],
            next_id: 3,
            ..Ledger::default()
        };
        let to = |pane: &str| {
            let mut actor = actor(pane);
            actor.session = session(&format!("{pane}-native"));
            actor
        };
        let sent = |ledger: &mut Ledger, from: &Actor, to: &Actor, intent: &str| {
            mailbox::send(ledger, from, to, intent, "body", "request", None, 5)
                .unwrap()
                .id
        };
        let agent_letter = sent(&mut ledger, &actor("w1:p1"), &to("w1:p2"), "live");
        let to_ended = sent(&mut ledger, &actor("w1:p1"), &to("w1:p3"), "ended");
        let notice = sent(
            &mut ledger,
            &Actor::hide("wake", "node"),
            &to("w1:p2"),
            "wake",
        );
        let unregistered = sent(&mut ledger, &actor("w1:p1"), &actor("w1:p4"), "none");
        let left = sent(&mut ledger, &actor("w1:p1"), &to("w1:p2"), "left");
        let work = sent(
            &mut ledger,
            &Actor::hide("desk", "node"),
            &to("w1:p2"),
            "work",
        );
        // The file as the build before this one wrote it.
        hide_platform::fs::private::create_new_file(&path).unwrap();
        let mut connection = Connection::open(&path).unwrap();
        let transaction = connection.transaction().unwrap();
        transaction.execute_batch(SCHEMA).unwrap();
        Changes::all(&ledger).write(&transaction).unwrap();
        let rows: Vec<(i64, String)> = transaction
            .prepare("SELECT seq, body FROM letters")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for (seq, body) in rows {
            let mut letter: Value = serde_json::from_str(&body).unwrap();
            let object = letter.as_object_mut().unwrap();
            object.remove("from");
            object.remove("to");
            if object["id"] == left.as_str() {
                object.insert("state".into(), json!("undelivered"));
                object.insert("waiting_answer".into(), json!(false));
                object.insert("finished_at_unix_ms".into(), json!(6));
            }
            transaction
                .execute(
                    "UPDATE letters SET body = ?1 WHERE seq = ?2",
                    params![letter.to_string(), seq],
                )
                .unwrap();
        }
        let rest: String = transaction
            .query_row("SELECT body FROM ledger", [], |row| row.get(0))
            .unwrap();
        let mut rest: Value = serde_json::from_str(&rest).unwrap();
        rest.as_object_mut().unwrap().remove("addressed");
        rest["node_clocks"] = json!({"mini": {"connected_ms": 60_000, "since": null}});
        transaction
            .execute("UPDATE ledger SET body = ?1", [rest.to_string()])
            .unwrap();
        transaction.pragma_update(None, "user_version", 1).unwrap();
        transaction.commit().unwrap();
        drop(connection);

        let ((_, read, opened), records) =
            crate::diagnostics::capture(|| LedgerStore::open(&path).unwrap());
        assert_eq!(opened, Opened::Upgraded);
        use ledger::State;
        let of = |id: &str| read.letters.iter().find(|letter| letter.id == id).unwrap();
        let cases = [
            (&agent_letter, State::Pending, Some("agent-1")),
            (&to_ended, State::NoRecipient, Some("agent-2")),
            (&notice, State::Expired, Some("agent-1")),
            (&unregistered, State::NoRecipient, None),
            (&left, State::Expired, Some("agent-1")),
            (&work, State::Pending, Some("agent-1")),
        ];
        for (id, state, to) in cases {
            assert_eq!((of(id).state, of(id).to.as_deref()), (state, to), "{id}");
            assert_eq!(of(id).from, None, "{id}: no registration sent it");
        }
        for id in [&to_ended, &notice, &unregistered] {
            assert!(
                !of(id).open() && of(id).finished_at_unix_ms.is_some(),
                "{id}"
            );
        }
        assert!(
            records
                .iter()
                .any(|record| record["kind"] == "ledger.upgraded"
                    && record["imported"] == false
                    && record["no_recipient"] == 2
                    && record["expired"] == 1)
        );
        let connection = Connection::open(&path).unwrap();
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        let rest: String = connection
            .query_row("SELECT body FROM ledger", [], |row| row.get(0))
            .unwrap();
        assert!(!rest.contains("node_clocks"), "{rest}");
        assert!(rest.contains(r#""addressed":true"#), "{rest}");
        drop(connection);
        let (_, again, opened) = LedgerStore::open(&path).unwrap();
        assert_eq!(opened, Opened::Existing);
        assert_eq!(again, read);
    }

    /// Going back to the build before the four ends (1.2.11) still reads the
    /// ledger: every letter's row spells its state in that build's words,
    /// and this build reads each end back as it was.
    #[test]
    fn every_letter_row_spells_its_state_in_the_words_of_the_build_before() {
        let (_root, state) = state();
        let path = hide_kit::layout::delivery_store(&state);
        let (mut store, before, _) = LedgerStore::open(&path).unwrap();
        let mut ledger = before.clone();
        use ledger::State;
        let ends = [
            State::Pending,
            State::Delivered,
            State::Acknowledged,
            State::Cancelled,
            State::Superseded,
            State::NoRecipient,
            State::Expired,
        ];
        for (index, end) in ends.iter().enumerate() {
            let id = send(&mut ledger, &format!("intent-{index}"), "body", 1);
            let letter = ledger.letters.iter_mut().find(|l| l.id == id).unwrap();
            letter.state = *end;
            if *end != State::Pending {
                letter.waiting_answer = false;
                letter.finished_at_unix_ms = Some(2);
            }
            // A superseded letter may carry the receipt that came after it
            // was replaced, as the build before lets a cancelled one.
            if matches!(
                end,
                State::Delivered | State::Acknowledged | State::Superseded
            ) {
                letter.hook_confirmed = Some(true);
            }
            // A report keeps how much of its body its sender wrote, a field
            // the build before ignores.
            if *end == State::Pending {
                letter.body = "body and the core's list".into();
                letter.written = Some("body".len());
            }
            // A returned letter acknowledged by its sender keeps its returned
            // state and its optional acknowledgement timestamp.
            if matches!(end, State::NoRecipient | State::Expired) {
                letter.return_acknowledged_at_unix_ms = Some(3);
            }
        }
        ledger.validate().unwrap();
        store.write(&before, &ledger).unwrap();
        // The words of `State` in the build before (1.2.11).
        let words = [
            "pending",
            "delivered",
            "acknowledged",
            "cancelled",
            "expired",
            "undelivered",
        ];
        let connection = Connection::open(&path).unwrap();
        let rows: Vec<Value> = connection
            .prepare("SELECT body FROM letters ORDER BY seq")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .map(|body| serde_json::from_str(&body.unwrap()).unwrap())
            .collect();
        let spelled: Vec<&str> = rows
            .iter()
            .map(|row| row["state"].as_str().unwrap())
            .collect();
        assert_eq!(
            spelled,
            [
                "pending",
                "delivered",
                "acknowledged",
                "cancelled",
                "cancelled",
                "undelivered",
                "expired"
            ]
        );
        assert!(spelled.iter().all(|state| words.contains(state)));
        drop((connection, store));
        let (_, read, opened) = LedgerStore::open(&path).unwrap();
        assert_eq!(opened, Opened::Existing);
        assert_eq!(read, ledger);
    }

    /// B24: the ledger each released build left is what the first start of
    /// this one reads, imported whole, and the file it was in stays as it
    /// was; a later start reads the store.
    #[test]
    fn every_released_ledger_is_imported_whole_and_its_old_file_stays_as_it_was() {
        let mut imported = 0;
        for fixture in crate::node_migration::upgrade_tests::fixtures() {
            let released = fixture.join("delivery-ledger.json");
            if !released.is_file() {
                continue;
            }
            let bytes = std::fs::read(&released).unwrap();
            let (_root, state) = state();
            let old = old_file(&state, &bytes);
            // What the released build itself started with.
            let expected = ledger::load(&old).unwrap();
            assert!(!expected.letters.is_empty() && !expected.agents.is_empty());
            let path = hide_kit::layout::delivery_store(&state);
            let (kept, records) = crate::diagnostics::capture(|| ledger::recover(&path).unwrap());
            let expected = as_upgraded(expected, &kept);
            assert_eq!(kept, expected, "{fixture:?}");
            assert!(
                records
                    .iter()
                    .any(|record| record["kind"] == "ledger.imported"
                        && record["letters"] == expected.letters.len()),
                "{records:?}"
            );
            assert_eq!(std::fs::read(&old).unwrap(), bytes, "{fixture:?}");
            assert!(hide_platform::fs::private::is_private(&path).unwrap());
            // The second start reads what the first kept and imports nothing.
            let (_, again, opened) = LedgerStore::open(&path).unwrap();
            assert_eq!(opened, Opened::Existing);
            assert_eq!(again, expected);
            assert_eq!(std::fs::read(&old).unwrap(), bytes);
            imported += 1;
        }
        assert!(imported >= 5, "only {imported} released ledgers were found");
    }

    /// B24, D-20: an import is one transaction with the tables it makes. A
    /// start cut short before it committed, or one that could not read the
    /// old file, leaves no ledger behind, and the next start imports again;
    /// the old file is never changed.
    #[test]
    fn a_start_that_did_not_finish_its_import_imports_again_and_never_touches_the_old_file() {
        let (_root, state) = state();
        let path = hide_kit::layout::delivery_store(&state);
        let mut ledger = Ledger::default();
        send(&mut ledger, "kept", "a letter from before the update", 1);
        let bytes = ledger.bytes().unwrap();

        // Cut short: the file was made, nothing committed.
        let old = old_file(&state, b"not a ledger");
        hide_platform::fs::private::create_new_file(&path).unwrap();
        assert_eq!(
            ledger::recover(&path).unwrap_err().code(),
            "ledger_unavailable"
        );
        assert_eq!(std::fs::read(&old).unwrap(), b"not a ledger");
        let version: i64 = Connection::open(&path)
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 0, "a refused import commits nothing");

        std::fs::remove_file(&old).unwrap();
        let old = old_file(&state, &bytes);
        let (_, read, opened) = LedgerStore::open(&path).unwrap();
        assert_eq!(opened, Opened::Imported);
        assert_eq!(read, as_upgraded(ledger, &read));
        assert_eq!(std::fs::read(&old).unwrap(), bytes);
    }

    /// B27, D-20: an older build started on the folder after this one reads
    /// `delivery-ledger.json` as the update found it, with its own loader,
    /// whatever this build sent, ended or dropped since; this build goes on
    /// from its store.
    #[test]
    fn an_older_build_started_after_this_one_reads_the_old_file_as_the_update_left_it() {
        let fixture = crate::node_migration::upgrade_tests::fixtures()
            .into_iter()
            .rev()
            .map(|folder| folder.join("delivery-ledger.json"))
            .find(|file| file.is_file())
            .unwrap();
        let bytes = std::fs::read(&fixture).unwrap();
        let (_root, state) = state();
        let old = old_file(&state, &bytes);
        let before = ledger::load(&old).unwrap();
        let path = hide_kit::layout::delivery_store(&state);
        let started = ledger::recover(&path).unwrap();

        // This build works on: a new letter, every registration ended, the
        // first letter gone.
        let mut after = started.clone();
        let sent = send(&mut after, "after-update", "sent after the update", 10);
        for agent in &mut after.agents {
            agent.ended = true;
        }
        after.letters.remove(0);
        let (mut store, held, _) = LedgerStore::open(&path).unwrap();
        store.write(&held, &after).unwrap();
        drop(store);

        // The older build's start.
        assert_eq!(std::fs::read(&old).unwrap(), bytes);
        let older = ledger::load(&old).unwrap();
        assert_eq!(older, before);
        assert!(!older.letters.iter().any(|letter| letter.id == sent));
        assert!(older.agents.iter().any(|agent| !agent.ended));
        // This build's next start reads its store, not the old file.
        let again = ledger::recover(&path).unwrap();
        assert_eq!(again, after);
        assert!(again.letters.iter().any(|letter| letter.id == sent));
    }

    /// Review round 4 (S1): a ledger an earlier build wrote reads each
    /// child's last word to its parent from its letters when the store opens
    /// it, and writes it, so it stays once the letter is let go.
    #[test]
    fn an_older_ledger_keeps_a_childs_word_once_its_letter_is_gone() {
        use crate::coordination::started::tests::register;
        let (_root, state) = state();
        let path = hide_kit::layout::delivery_store(&state);
        let mut ledger = Ledger::default();
        let mut ids = Vec::new();
        for pane in ["w1:p1", "w1:p2"] {
            let id = register(&mut ledger, &actor(pane));
            // A registration keeps its session, its actor the session's digest.
            let record = ledger.agents.iter_mut().find(|r| r.id == id).unwrap();
            record.session = format!("{pane}-session");
            record.actor.session = crate::engine::tokens::session_digest(&record.session);
            ids.push(id);
        }
        let (parent_id, child_id) = (ids[0].clone(), ids[1].clone());
        let actor_of = |ledger: &Ledger, id: &str| {
            ledger
                .agents
                .iter()
                .find(|record| record.id == id)
                .unwrap()
                .actor
                .clone()
        };
        let (parent, child) = (actor_of(&ledger, &parent_id), actor_of(&ledger, &child_id));
        let record = |ledger: &Ledger| {
            ledger
                .agents
                .iter()
                .find(|record| record.id == child_id)
                .cloned()
                .unwrap()
        };
        ledger
            .agents
            .iter_mut()
            .find(|record| record.id == child_id)
            .unwrap()
            .parent = Some(parent_id);
        mailbox::send(
            &mut ledger,
            &child,
            &parent,
            "done",
            "body",
            "report",
            None,
            7,
        )
        .unwrap();
        assert_eq!(record(&ledger).said_at, Some(7));
        ledger.validate().unwrap();
        // As an earlier build wrote it.
        ledger
            .agents
            .iter_mut()
            .for_each(|record| record.said_at = None);
        let (mut store, empty, _) = LedgerStore::open(&path).unwrap();
        store.write(&empty, &ledger).unwrap();
        store.connection.execute_batch(
            "CREATE TRIGGER refuse_said BEFORE UPDATE ON agents              BEGIN SELECT RAISE(ABORT, 'cannot write said_at'); END;",
        ).unwrap();
        assert!(
            LedgerStore::open(&path).is_err(),
            "refuse an undurable fill"
        );
        let refused = read_from(&store.connection).unwrap();
        assert_eq!(record(&refused).said_at, None);
        assert_eq!(refused.letters, ledger.letters, "keep the source letter");
        store
            .connection
            .execute_batch("DROP TRIGGER refuse_said")
            .unwrap();
        drop(store);
        let (mut store, opened, _) = LedgerStore::open(&path).unwrap();
        assert_eq!(record(&opened).said_at, Some(7));
        let mut gone = opened.clone();
        gone.letters.clear();
        store.write(&opened, &gone).unwrap();
        drop(store);
        let (_, reopened, _) = LedgerStore::open(&path).unwrap();
        assert_eq!(record(&reopened).said_at, Some(7), "kept on the disk");
    }

    /// A ledger an earlier build wrote, holding a request that waits on its
    /// answer and a letter of the asked agent's to its asker still waiting
    /// for the asker, opens with the letter linked as that request's answer
    /// and the request's wait ended, still pending for the asked agent, and
    /// keeps the link on the disk (docs/delivery/letters-while-working.md, A
    /// letter from the agent it waits on).
    #[test]
    fn a_ledger_an_earlier_build_wrote_opens_with_its_waiting_requests_answered() {
        let (_root, state) = state();
        let path = hide_kit::layout::delivery_store(&state);
        let (a, b) = (actor("w1:p1"), actor("w1:p2"));
        let mut ledger = Ledger::default();
        let asked = mailbox::send(&mut ledger, &a, &b, "ask", "which?", "request", None, 1)
            .unwrap()
            .id;
        // As an earlier build wrote them: the request still waits and the
        // progress letter names nothing.
        let news = mailbox::send(&mut ledger, &b, &a, "news", "a.txt", "progress", None, 2)
            .unwrap()
            .id;
        for letter in &mut ledger.letters {
            letter.answers = None;
            if letter.id == asked {
                letter.waiting_answer = true;
            }
        }
        ledger.validate().unwrap();
        let (mut store, empty, _) = LedgerStore::open(&path).unwrap();
        store.write(&empty, &ledger).unwrap();
        drop(store);
        let find = |ledger: &Ledger, id: &str| {
            ledger
                .letters
                .iter()
                .find(|letter| letter.id == id)
                .cloned()
                .unwrap()
        };
        let (_, opened, _) = LedgerStore::open(&path).unwrap();
        assert_eq!(
            find(&opened, &news).answers.as_deref(),
            Some(asked.as_str())
        );
        let request = find(&opened, &asked);
        assert!(!request.waiting_answer);
        assert_eq!(request.state, ledger::State::Pending, "b still receives it");
        assert!(opened.rings(&find(&opened, &news), |_| false));
        assert!(opened.wakes(&find(&opened, &news), |_| false));
        let (_, reopened, _) = LedgerStore::open(&path).unwrap();
        assert_eq!(reopened, opened, "kept on the disk");
    }

    /// D-31: a write is the rows that changed. A ledger kept as it is writes
    /// nothing; one letter confirmed and another dropped are two rows.
    #[test]
    fn a_write_puts_only_the_rows_that_changed() {
        let (_root, state) = state();
        let path = hide_kit::layout::delivery_store(&state);
        let (mut store, empty, opened) = LedgerStore::open(&path).unwrap();
        assert_eq!(opened, Opened::Fresh);
        let mut first = Ledger::default();
        for index in 0..3 {
            send(&mut first, &format!("letter-{index}"), "body", 1);
        }
        store.write(&empty, &first).unwrap();
        let written = |store: &LedgerStore| store.connection.total_changes();

        let before = written(&store);
        store.write(&first, &first.clone()).unwrap();
        assert_eq!(written(&store), before, "an unchanged ledger writes no row");

        let mut second = first.clone();
        let confirmed = second.letters[1].id.clone();
        mailbox::apply(
            &mut second,
            &actor("w1:p2"),
            None,
            &Command::Confirm {
                ids: vec![confirmed],
            },
            2,
        )
        .unwrap();
        second.letters.remove(0);
        assert_eq!(second.next_id, first.next_id);
        store.write(&first, &second).unwrap();
        assert_eq!(written(&store) - before, 2);
        drop(store);
        assert_eq!(load(&path).unwrap(), second);
    }

    /// B29: a write the file cannot take is refused before its commit, so
    /// the file keeps what it held, and the failure says what SQLite
    /// answered without a path or a letter's text.
    #[test]
    fn a_write_the_file_cannot_take_is_refused_and_the_file_keeps_what_it_held() {
        let (_root, state) = state();
        let path = hide_kit::layout::delivery_store(&state);
        let (mut store, empty, _) = LedgerStore::open(&path).unwrap();
        let mut held = Ledger::default();
        send(&mut held, "small", "fits", 1);
        store.write(&empty, &held).unwrap();
        // The file may not grow past the pages it has.
        let pages: i64 = store
            .connection
            .pragma_query_value(None, "page_count", |row| row.get(0))
            .unwrap();
        store
            .connection
            .pragma_update(None, "max_page_count", pages)
            .unwrap();
        let mut bigger = held.clone();
        for index in 0..8 {
            send(&mut bigger, &format!("big-{index}"), &"y".repeat(16_000), 2);
        }
        let error = store.write(&held, &bigger).unwrap_err();
        assert!(!error.uncertain());
        assert_eq!(error.code(), "ledger_unavailable");
        assert_eq!(error.diagnostic()["phase"], "store_refused");
        assert_eq!(error.diagnostic()["sqlite"], "full");
        assert!(!error.diagnostic().to_string().contains("yyyy"));
        drop(store);
        assert_eq!(load(&path).unwrap(), held);
    }

    /// The ids a failed write names are the records it was to put or take
    /// away, and no more than the first sixteen of each.
    #[test]
    fn a_failed_writes_diagnostic_names_the_records_it_was_to_keep() {
        let mut before = Ledger::default();
        let gone = send(&mut before, "gone", "body", 1);
        let mut after = before.clone();
        after.letters.clear();
        let sent: Vec<String> = (0..20)
            .map(|index| send(&mut after, &format!("new-{index}"), "secret body", 2))
            .collect();
        let diagnostic = Changes::between(&before, &after).diagnostic();
        assert_eq!(diagnostic["letters"]["count"], 21);
        let named = diagnostic["letters"]["ids"].as_array().unwrap();
        assert_eq!(named.len(), 16);
        assert_eq!(named[0], json!(sent[0]));
        assert_eq!(diagnostic["agents"]["count"], 0);
        assert_eq!(diagnostic["ledger_row"], true);
        assert!(!diagnostic.to_string().contains("secret body"));
        let only_gone = Changes::between(
            &before,
            &Ledger {
                letters: Vec::new(),
                ..before.clone()
            },
        )
        .diagnostic();
        assert_eq!(only_gone["letters"]["ids"], json!([gone]));
    }

    /// A file a newer build made, or one that is not a ledger, is refused
    /// and kept as it is; nothing is imported over it.
    #[test]
    fn a_newer_or_damaged_file_is_refused_and_kept() {
        let (_root, state) = state();
        let path = hide_kit::layout::delivery_store(&state);
        drop(LedgerStore::open(&path).unwrap());
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        let mut old = Ledger::default();
        send(&mut old, "old", "body", 1);
        old_file(&state, &old.bytes().unwrap());
        assert_eq!(
            LedgerStore::open(&path).err().unwrap(),
            "ledger_unavailable"
        );
        let version: i64 = Connection::open(&path)
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION + 1);
    }

    /// What each agent saw of its status cells is a row per registration:
    /// kept across a reopen, changed by its own row, and gone when the agent
    /// has nothing seen.
    #[test]
    fn what_each_agent_saw_is_a_row_of_its_own_and_outlives_a_reopen() {
        let (_root, state) = state();
        let path = hide_kit::layout::delivery_store(&state);
        let (mut store, empty, _) = LedgerStore::open(&path).unwrap();
        let mut first = Ledger::default();
        send(&mut first, "letter", "body", 1);
        first.status_seen.insert(
            "agent-1".into(),
            BTreeMap::from([("node:mission-1:fix".into(), 3)]),
        );
        first
            .status_seen
            .insert("agent-2".into(), BTreeMap::from([("letter:9".into(), 7)]));
        store.write(&empty, &first).unwrap();
        let before = store.connection.total_changes();
        let mut second = first.clone();
        second.status_seen.remove("agent-2");
        second
            .status_seen
            .get_mut("agent-1")
            .unwrap()
            .insert("child:w1:p2".into(), 4);
        store.write(&first, &second).unwrap();
        assert_eq!(
            store.connection.total_changes() - before,
            2,
            "one row put, one taken away"
        );
        drop(store);
        assert_eq!(load(&path).unwrap().status_seen, second.status_seen);
    }

    /// A file a build before the `seen` table made gets the table on its
    /// first open, keeps every row it held, and stays at schema version 1.
    #[test]
    fn a_version_one_file_gets_the_seen_table_and_keeps_its_rows() {
        let (_root, state) = state();
        let path = hide_kit::layout::delivery_store(&state);
        let (mut store, empty, _) = LedgerStore::open(&path).unwrap();
        let mut ledger = Ledger::default();
        send(&mut ledger, "kept", "body", 1);
        store.write(&empty, &ledger).unwrap();
        drop(store);
        Connection::open(&path)
            .unwrap()
            .execute_batch("DROP TABLE seen;")
            .unwrap();
        let (mut store, read, opened) = LedgerStore::open(&path).unwrap();
        assert_eq!(opened, Opened::Existing);
        assert_eq!(read, ledger);
        let version: i64 = store
            .connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1, "an additive table raises no version");
        let mut seen = ledger.clone();
        seen.status_seen
            .insert("agent-1".into(), BTreeMap::from([("letter:1".into(), 1)]));
        store.write(&ledger, &seen).unwrap();
        drop(store);
        assert_eq!(load(&path).unwrap(), seen);
    }

    /// Going back to a build that does not know the `seen` table (1.2.11)
    /// reads the ledger as it did: the file is still version 1, and that
    /// build's read, its four tables' size, its ledger row and its records,
    /// finds every letter, the table left alone.
    #[test]
    fn an_older_reader_opens_a_file_that_has_the_seen_table() {
        let (_root, state) = state();
        let path = hide_kit::layout::delivery_store(&state);
        let (mut store, empty, _) = LedgerStore::open(&path).unwrap();
        let mut ledger = Ledger::default();
        send(&mut ledger, "kept", "body", 1);
        ledger
            .status_seen
            .insert("agent-1".into(), BTreeMap::from([("letter:1".into(), 1)]));
        store.write(&empty, &ledger).unwrap();
        drop(store);
        // The read 1.2.11 makes, as it was written then.
        let connection = Connection::open(&path).unwrap();
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1);
        let stored: i64 = connection
            .query_row(
                "SELECT (SELECT coalesce(sum(length(CAST(body AS BLOB))), 0) FROM ledger) \
                 + (SELECT coalesce(sum(length(CAST(body AS BLOB))), 0) FROM letters) \
                 + (SELECT coalesce(sum(length(CAST(body AS BLOB))), 0) FROM agents) \
                 + (SELECT coalesce(sum(length(CAST(body AS BLOB))), 0) FROM spawns)",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(stored > 0 && stored <= FILE_LIMIT as i64);
        let rest: String = connection
            .query_row("SELECT body FROM ledger WHERE only = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        let rest: Rest = serde_json::from_str(&rest).unwrap();
        let older = rest.with(
            rows(&connection).unwrap(),
            rows(&connection).unwrap(),
            rows(&connection).unwrap(),
        );
        older.validate().unwrap();
        let mut expected = ledger.clone();
        expected.status_seen.clear();
        assert_eq!(older, expected, "every letter, nothing of what was seen");
    }
}

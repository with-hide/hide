//! Calls, daily totals and checkpoints are one transaction. After the first
//! backfill, days outside the event horizon are frozen and never added again.
//! A damaged store is refused, never rebuilt: its old daily totals may be
//! the only remaining record after an agent deletes its source history.
//!
//! A call row holds each value its readers need once (with-hide/hide-private#672):
//! its key as 32 bytes, its node by number, its tokens as numbers and its
//! session and folder by the number of a `places` row, so a call costs about
//! a fifth of the whole-event JSON a version 3 store kept. A version 3 store
//! is converted in place, a batch per step ([`Store::convert`]), and then
//! compacted once ([`Store::compact`]).
//!
//! A build from before this format opens a converted store as it opens its
//! own: the version stays 3 and every table it uses stays, `events` empty.
//! It records Hide AI's calls into `ai_daily` as before, but `events`
//! refuses its write of a native call, which it could not tell from one
//! this build already counted; the refusal rolls its whole ingest back,
//! checkpoint included, so the call waits in its native file and this
//! build counts it once on return.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use hide_session::{
    Agent,
    usage::{Candidate, Checkpoint, Event, Step, Tokens, UNNAMED_MODEL},
};
use rusqlite::{Connection, ErrorCode, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::{DAILY_DAYS, DAILY_LIMIT, DAY_MS, EVENT_DAYS, EVENT_LIMIT, local_day};
mod ai;
pub use ai::{AiPart, AiRecorded, AiRow, AiUnknown};
mod named;
mod peer;
pub use peer::{Received, Updated};
mod stream;
#[cfg(test)]
pub(crate) mod v3_fixture;

/// The oldest layout a build reads and writes this store correctly in. The
/// calls format did not raise it: every table a version 3 build uses is
/// still here, and `calls` beside them marks a converted store.
const VERSION: i64 = 3;
const DEVICE_LIMIT: usize = 32;
const BATCH_LIMIT: usize = 8192;
const CHECKPOINT_BYTES: usize = 16 * 1024;
/// The calls and what they name. `places` holds each (node, agent, session,
/// folder) a call ran in once, with the newest call's time, so the place
/// leaves with its last call ([`Store::prune`]); every place has had a call
/// of its own, so a node's places never outnumber its calls. A call's folder
/// is `''` when the native record named none, which no folder can be
/// (`valid_name`). `calls_node_at` serves the projects' costs and pruning;
/// beside a table without rowids it carries the primary key too, ascending
/// after the newest-first time, so a read ordered by time (newest first),
/// agent and key sorts nothing. `events_closed` refuses a call an older
/// build would write into `events`, so no call is ever counted in both.
/// A node names its device's calls by number; how many calls a device has
/// in both tables stays `devices.calls`, the one count either build reads
/// against its limit.
const CALLS_SCHEMA: &str = "
CREATE TABLE nodes(id INTEGER PRIMARY KEY, device TEXT NOT NULL UNIQUE);
CREATE TABLE places(id INTEGER PRIMARY KEY, node INTEGER NOT NULL, agent TEXT NOT NULL,
    session TEXT NOT NULL, cwd TEXT NOT NULL, last_at INTEGER NOT NULL,
    UNIQUE(node,agent,session,cwd));
CREATE TABLE calls(node INTEGER NOT NULL, agent TEXT NOT NULL, key BLOB NOT NULL,
    at INTEGER NOT NULL, day TEXT NOT NULL, model TEXT NOT NULL, place INTEGER NOT NULL,
    provider TEXT, input INTEGER NOT NULL, output INTEGER NOT NULL,
    cache_read INTEGER NOT NULL, cache_write INTEGER NOT NULL,
    cache_write_1h INTEGER NOT NULL, reasoning INTEGER, cost INTEGER,
    incomplete INTEGER NOT NULL, PRIMARY KEY(node,agent,key)) WITHOUT ROWID;
CREATE INDEX calls_node_at ON calls(node,at DESC);
CREATE TRIGGER events_closed BEFORE INSERT ON events
    BEGIN SELECT RAISE(ABORT,'usage_calls_format'); END;
";
/// The tables a version 3 build made, kept for one that opens this store:
/// a version 3 store has them, and a new store is made with them.
const SCHEMA: &str = "
CREATE TABLE events(device TEXT NOT NULL, agent TEXT NOT NULL, key TEXT NOT NULL,
    day TEXT NOT NULL, fingerprint BLOB NOT NULL, at INTEGER NOT NULL,
    event TEXT NOT NULL, PRIMARY KEY(device,agent,key));
CREATE INDEX events_at ON events(at);
CREATE TABLE backfills(device TEXT NOT NULL, agent TEXT NOT NULL,
    completed INTEGER NOT NULL DEFAULT 0, frozen_at INTEGER NOT NULL DEFAULT 0,
    limited INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY(device,agent));
CREATE TABLE daily(device TEXT NOT NULL, agent TEXT NOT NULL, day TEXT NOT NULL,
    model TEXT NOT NULL, totals TEXT NOT NULL, PRIMARY KEY(device,agent,day,model));
CREATE INDEX daily_day ON daily(day);
CREATE TABLE cursors(device TEXT NOT NULL, agent TEXT NOT NULL, path TEXT NOT NULL,
    stamp TEXT NOT NULL, checkpoint TEXT NOT NULL, PRIMARY KEY(device,agent,path));
CREATE TABLE devices(device TEXT PRIMARY KEY, calls INTEGER NOT NULL DEFAULT 0);
CREATE TABLE price_cache(slot INTEGER PRIMARY KEY CHECK(slot=1), value TEXT NOT NULL);
PRAGMA user_version=3;
";
/// A version 3 store gains the calls tables in one transaction that moves
/// no call: its `events` stay where they are, with their indexes, until
/// [`Store::convert`] has moved them all, so an older build that opens the
/// store halfway reads and prunes them as it always did. Each device
/// becomes a node; its count in `devices` already counts the calls a move
/// carries from one table to the other.
const START_CONVERSION: &str = "INSERT INTO nodes(device) SELECT device FROM devices;";
/// The calls one conversion step moves, in one transaction: about half a
/// second on a loaded Mac, so 640,000 calls take one to two minutes of
/// steps while a window is open.
const CONVERT_BATCH: usize = 4096;
/// The store's size limit in 4 KiB pages: 512 MiB.
const PAGE_LIMIT: u64 = 131_072;
/// A conversion step's own budget: every step reads and writes thousands of
/// calls, past an ordinary step's 250 ms on a machine under load.
const CONVERT_BUDGET: Duration = Duration::from_secs(30);
/// Compacting rewrites the whole file once: four seconds for a converted
/// 640,000-call store on a loaded Mac.
const COMPACT_BUDGET: Duration = Duration::from_secs(120);

/// Hide's own background AI, counted by day, provider, model and feature.
/// Added beside the session tables without a version bump, so an older build
/// opens the same file and ignores them (PRD hide-ai-usage-split D-10).
/// `limited_day` is the earliest day whose calls found the row cap full.
const AI_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS ai_daily(day TEXT NOT NULL, provider TEXT NOT NULL,
    model TEXT NOT NULL, feature TEXT NOT NULL, totals TEXT NOT NULL,
    unknown INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(day,provider,model,feature));
CREATE INDEX IF NOT EXISTS ai_daily_day ON ai_daily(day);
CREATE TABLE IF NOT EXISTS ai_state(slot INTEGER PRIMARY KEY CHECK(slot=1), limited_day TEXT);
";
/// The own node's calls of a window, newest first. `(node, agent, key)` is
/// the primary key, so the order is total: past the limit the same calls are
/// read whichever plan SQLite chooses, and by `calls_node_at` none is sorted.
const RECENT_CALLS: &str = "SELECT c.agent,c.day,c.key,c.at,c.model,c.input,c.output,c.cache_read,\
    c.cache_write,c.cache_write_1h,c.reasoning,c.cost,c.incomplete,c.provider,p.session,p.cwd \
    FROM calls c JOIN places p ON p.id=c.place \
    WHERE c.node=(SELECT id FROM nodes WHERE device=?1) AND c.at>=?2 \
    ORDER BY c.at DESC,c.agent,c.key LIMIT ?3";
/// One stored call by its identity, with the day it was counted on.
const STORED_CALL: &str = "SELECT c.day,c.key,c.at,c.model,c.input,c.output,c.cache_read,\
    c.cache_write,c.cache_write_1h,c.reasoning,c.cost,c.incomplete,c.provider,p.session,p.cwd \
    FROM calls c JOIN places p ON p.id=c.place WHERE c.node=?1 AND c.agent=?2 AND c.key=?3";
/// Distinct (day, provider, model, feature) rows kept for Hide AI. About 400
/// days of four features, two providers and a few models each.
pub const AI_ROW_LIMIT: usize = 40_000;

/// No error returned by this boundary includes source content or paths.
fn failed(error: rusqlite::Error) -> &'static str {
    match error.sqlite_error_code() {
        Some(ErrorCode::DiskFull) => "usage_store_full",
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => "usage_store_busy",
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => "usage_store_corrupt",
        Some(ErrorCode::OperationInterrupted) => "usage_store_budget",
        _ => "usage_store_failed",
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Totals {
    pub tokens: Tokens,
    pub calls: u64,
    pub recorded_cost_micro_usd: u64,
    pub missing_cost_calls: u64,
    pub incomplete_calls: u64,
    /// Native provider ids only. Bounded by the model/provider vocabulary.
    pub providers: Vec<String>,
    /// Fixed token-only bands preserve whole-call tier pricing after event
    /// expiry. There are no call identities or source paths in these bands.
    #[serde(default)]
    pub price_bands: [Tokens; 4],
}

fn plus(a: &mut u64, b: u64) -> Result<(), &'static str> {
    *a = a.checked_add(b).ok_or("usage_total_overflow")?;
    Ok(())
}

fn minus(a: &mut u64, b: u64) -> Result<(), &'static str> {
    *a = a.checked_sub(b).ok_or("usage_total_inconsistent")?;
    Ok(())
}

fn minus_tokens(a: &mut Tokens, b: &Tokens) -> Result<(), &'static str> {
    minus(&mut a.input, b.input)?;
    minus(&mut a.output, b.output)?;
    minus(&mut a.cache_read, b.cache_read)?;
    minus(&mut a.cache_write, b.cache_write)?;
    minus(&mut a.cache_write_1h, b.cache_write_1h)?;
    if let Some(n) = b.reasoning {
        minus(a.reasoning.as_mut().ok_or("usage_total_inconsistent")?, n)?;
    }
    Ok(())
}

/// The price band a call's whole prompt selects.
fn price_band(tokens: &Tokens) -> Result<usize, &'static str> {
    tokens
        .input
        .checked_add(tokens.cache_read)
        .and_then(|n| n.checked_add(tokens.cache_write))
        .map(super::prices::prompt_band)
        .ok_or("usage_total_overflow")
}

impl Totals {
    fn add(&mut self, event: &Event) -> Result<(), &'static str> {
        self.add_call(
            &event.tokens,
            event.recorded_cost_micro_usd,
            event.incomplete,
            event.provider.as_deref(),
        )
    }

    /// Takes out a call [`Self::add`] put in. The provider it named stays
    /// named: how many calls named it is not kept.
    fn remove(&mut self, event: &Event) -> Result<(), &'static str> {
        minus_tokens(&mut self.tokens, &event.tokens)?;
        minus_tokens(
            &mut self.price_bands[price_band(&event.tokens)?],
            &event.tokens,
        )?;
        minus(&mut self.calls, 1)?;
        match event.recorded_cost_micro_usd.filter(|_| !event.incomplete) {
            Some(cost) => minus(&mut self.recorded_cost_micro_usd, cost)?,
            None => minus(&mut self.missing_cost_calls, 1)?,
        }
        minus(&mut self.incomplete_calls, u64::from(event.incomplete))
    }

    /// One call's tokens into the totals and into the price band its prompt
    /// size selects. Hide AI's own calls come through here too, with no
    /// recorded cost, so the same price table reads them.
    pub(super) fn add_call(
        &mut self,
        tokens: &Tokens,
        recorded_cost_micro_usd: Option<u64>,
        incomplete: bool,
        provider: Option<&str>,
    ) -> Result<(), &'static str> {
        plus(&mut self.tokens.input, tokens.input)?;
        plus(&mut self.tokens.output, tokens.output)?;
        plus(&mut self.tokens.cache_read, tokens.cache_read)?;
        plus(&mut self.tokens.cache_write, tokens.cache_write)?;
        plus(&mut self.tokens.cache_write_1h, tokens.cache_write_1h)?;
        if let Some(n) = tokens.reasoning {
            plus(self.tokens.reasoning.get_or_insert(0), n)?;
        }
        let band = &mut self.price_bands[price_band(tokens)?];
        plus(&mut band.input, tokens.input)?;
        plus(&mut band.output, tokens.output)?;
        plus(&mut band.cache_read, tokens.cache_read)?;
        plus(&mut band.cache_write, tokens.cache_write)?;
        plus(&mut band.cache_write_1h, tokens.cache_write_1h)?;
        if let Some(n) = tokens.reasoning {
            plus(band.reasoning.get_or_insert(0), n)?;
        }
        plus(&mut self.calls, 1)?;
        if let Some(cost) = recorded_cost_micro_usd.filter(|_| !incomplete) {
            plus(&mut self.recorded_cost_micro_usd, cost)?;
        } else {
            plus(&mut self.missing_cost_calls, 1)?;
        }
        plus(&mut self.incomplete_calls, u64::from(incomplete))?;
        if let Some(provider) = provider
            && !self.providers.iter().any(|known| known == provider)
        {
            if self.providers.len() == 32 {
                return Err("usage_provider_capacity");
            }
            self.providers.push(provider.to_owned());
            self.providers.sort();
        }
        Ok(())
    }

    pub fn new_tokens(&self) -> Result<u64, &'static str> {
        self.tokens
            .input
            .checked_add(self.tokens.output)
            .and_then(|n| n.checked_add(self.tokens.cache_write))
            .ok_or("usage_total_overflow")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Daily {
    pub device: String,
    pub agent: String,
    pub day: String,
    pub model: String,
    pub totals: Totals,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ingested {
    pub added: usize,
    pub repeated: usize,
    pub changed: usize,
    pub updated: usize,
    pub invalid: usize,
    pub expired: usize,
    pub limited: usize,
    /// The newest call this ingest added or rewrote, so a reader of recent
    /// calls only can tell whether it moved.
    pub newest_ms: Option<u64>,
}

pub struct Store {
    connection: Connection,
    /// The clock every step's budget is measured on.
    clock: fn() -> Instant,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, &'static str> {
        Self::open_with_clock(path, Instant::now)
    }

    /// A test that is not about the budgets holds this clock still.
    fn open_with_clock(path: &Path, clock: fn() -> Instant) -> Result<Self, &'static str> {
        Self::open_limited(path, clock, PAGE_LIMIT)
    }

    /// A test of a store at its page limit names a limit its small store
    /// reaches.
    fn open_limited(
        path: &Path,
        clock: fn() -> Instant,
        page_limit: u64,
    ) -> Result<Self, &'static str> {
        hide_platform::fs::private::open_own_file(path, true)
            .map_err(|_| "usage_store_unavailable")?;
        let connection = Connection::open(path).map_err(failed)?;
        connection
            .busy_timeout(Duration::from_millis(100))
            .map_err(failed)?;
        let mut store = Self { connection, clock };
        store.budget();
        let version: i64 = store
            .connection
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(failed)?;
        if !(0..=VERSION).contains(&version) {
            return Err("usage_store_newer");
        }
        store
            .connection
            .execute_batch(&format!(
                "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON; \
             PRAGMA max_page_count={page_limit}; PRAGMA wal_autocheckpoint=256;"
            ))
            .map_err(failed)?;
        if version == 0 {
            let tables: u64 = store
                .connection
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type='table'",
                    [],
                    |r| r.get(0),
                )
                .map_err(failed)?;
            if tables != 0 {
                return Err("usage_store_schema");
            }
            store
                .connection
                .execute_batch(&format!("BEGIN;{SCHEMA}{CALLS_SCHEMA}COMMIT;"))
                .map_err(failed)?;
        } else if version == 1 {
            store.connection.execute_batch("BEGIN; CREATE TABLE price_cache(slot INTEGER PRIMARY KEY CHECK(slot=1), value TEXT NOT NULL); PRAGMA user_version=2; COMMIT;").map_err(failed)?;
        }
        if version == 1 || version == 2 {
            store.connection.execute_batch("BEGIN; ALTER TABLE backfills ADD COLUMN limited INTEGER NOT NULL DEFAULT 0; PRAGMA user_version=3; COMMIT;").map_err(failed)?;
        }
        let converted: bool = store
            .connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='calls')",
                [],
                |r| r.get(0),
            )
            .map_err(failed)?;
        if !converted {
            store.budget_of(CONVERT_BUDGET);
            let started = store
                .connection
                .transaction()
                .map_err(failed)
                .and_then(|tx| {
                    tx.execute_batch(&format!("{CALLS_SCHEMA}{START_CONVERSION}"))
                        .map_err(failed)?;
                    tx.commit().map_err(failed)
                });
            match started {
                Ok(()) => {}
                // An older build filled the store to its page limit, which
                // leaves no page for the new tables: the first step frees
                // its calls' pages before it makes them.
                Err("usage_store_full") => {
                    store.convert_batch(true)?;
                }
                Err(code) => return Err(code),
            }
            store.budget();
        }
        store.connection.execute_batch(AI_SCHEMA).map_err(failed)?;
        store
            .connection
            .execute_batch(peer::PEER_SCHEMA)
            .map_err(failed)?;
        Ok(store)
    }

    fn budget(&self) {
        self.budget_of(Duration::from_millis(250));
    }

    fn budget_of(&self, limit: Duration) {
        let clock = self.clock;
        let start = clock();
        self.connection
            .progress_handler(1000, Some(move || clock().duration_since(start) >= limit));
    }

    pub fn prices(&self) -> Result<super::prices::Cache, &'static str> {
        self.budget();
        let value: Option<String> = self
            .connection
            .query_row("SELECT value FROM price_cache WHERE slot=1", [], |row| {
                row.get(0)
            })
            .optional()
            .map_err(failed)?;
        let cache: super::prices::Cache = match value {
            Some(value) if value.len() <= super::prices::CACHE_LIMIT => decode(&value)?,
            Some(_) => return Err("usage_prices_capacity"),
            None => return Ok(Default::default()),
        };
        cache.validate()?;
        Ok(cache)
    }

    pub fn save_prices(&mut self, cache: &super::prices::Cache) -> Result<(), &'static str> {
        cache.validate()?;
        let value = encode(cache)?;
        if value.len() > super::prices::CACHE_LIMIT {
            return Err("usage_prices_capacity");
        }
        self.budget();
        self.connection.execute("INSERT INTO price_cache VALUES(1,?1) ON CONFLICT(slot) DO UPDATE SET value=excluded.value", [value]).map_err(failed)?;
        Ok(())
    }

    /// A discarded event cannot be recovered from an advanced cursor. Keep
    /// that loss visible across discovery and restart, with the same commit.
    pub fn limited(&self, device: &str, agent: Agent) -> Result<bool, &'static str> {
        self.budget();
        self.connection
            .query_row(
                "SELECT limited FROM backfills WHERE device=?1 AND agent=?2",
                params![device, agent.as_str()],
                |row| row.get(0),
            )
            .optional()
            .map(|v| v.unwrap_or(false))
            .map_err(failed)
    }

    pub fn checkpoint(
        &self,
        device: &str,
        agent: Agent,
        path: &str,
    ) -> Result<Option<(Candidate, Checkpoint)>, &'static str> {
        self.budget();
        let row: Option<(String, String)> = self
            .connection
            .query_row(
                "SELECT stamp,checkpoint FROM cursors WHERE device=?1 AND agent=?2 AND path=?3",
                params![device, agent.as_str(), path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(failed)?;
        row.map(|(stamp, checkpoint)| Ok((decode(&stamp)?, decode(&checkpoint)?)))
            .transpose()
    }

    /// Deleted native files need no cursor; their totals and dedup receipts
    /// remain. A capped or incomplete listing must never call this method.
    pub fn retire_cursors(
        &mut self,
        device: &str,
        agent: Agent,
        live: &[Candidate],
    ) -> Result<(), &'static str> {
        if live.len() > hide_session::usage::CANDIDATE_LIMIT {
            return Err("usage_candidate_capacity");
        }
        self.budget();
        let live: std::collections::HashSet<_> = live
            .iter()
            .map(|candidate| candidate.path.as_str())
            .collect();
        let tx = self.connection.transaction().map_err(failed)?;
        let paths = {
            let mut query = tx
                .prepare("SELECT path FROM cursors WHERE device=?1 AND agent=?2 LIMIT ?3")
                .map_err(failed)?;
            query
                .query_map(
                    params![
                        device,
                        agent.as_str(),
                        hide_session::usage::CANDIDATE_LIMIT + 1
                    ],
                    |row| row.get::<_, String>(0),
                )
                .map_err(failed)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(failed)?
        };
        if paths.len() > hide_session::usage::CANDIDATE_LIMIT {
            return Err("usage_candidate_capacity");
        }
        for path in paths {
            if !live.contains(path.as_str()) {
                tx.execute(
                    "DELETE FROM cursors WHERE device=?1 AND agent=?2 AND path=?3",
                    params![device, agent.as_str(), path],
                )
                .map_err(failed)?;
            }
        }
        tx.commit().map_err(failed)
    }

    /// The checkpoint advances in the same commit as the dedup receipt and
    /// rollup. Losing a reply or replaying a copied file cannot add twice.
    pub fn ingest(
        &mut self,
        device: &str,
        agent: Agent,
        candidate: &Candidate,
        step: &Step,
        now: u64,
        zone: &jiff::tz::TimeZone,
    ) -> Result<Ingested, &'static str> {
        valid_name(device, 128)?;
        if !agent.counts_usage() || step.events.len() > BATCH_LIMIT {
            return Err("usage_batch_invalid");
        }
        let path = candidate.path.as_str();
        valid_name(path, 4096)?;
        let stamp = encode(candidate)?;
        let checkpoint = encode(&step.checkpoint)?;
        if checkpoint.len() > CHECKPOINT_BYTES {
            return Err("usage_checkpoint_capacity");
        }
        self.budget();
        let tx = self.connection.transaction().map_err(failed)?;
        let calls: Option<usize> = tx
            .query_row("SELECT calls FROM devices WHERE device=?1", [device], |r| {
                r.get(0)
            })
            .optional()
            .map_err(failed)?;
        let mut calls = match calls {
            Some(calls) => calls,
            None => {
                let n: usize = tx
                    .query_row("SELECT count(*) FROM devices", [], |r| r.get(0))
                    .map_err(failed)?;
                if n >= DEVICE_LIMIT {
                    return Err("usage_device_capacity");
                }
                tx.execute("INSERT INTO devices(device) VALUES(?1)", [device])
                    .map_err(failed)?;
                0
            }
        };
        // An older build adds a device it meets to `devices` only.
        tx.execute("INSERT OR IGNORE INTO nodes(device) VALUES(?1)", [device])
            .map_err(failed)?;
        let node: i64 = tx
            .query_row("SELECT id FROM nodes WHERE device=?1", [device], |r| {
                r.get(0)
            })
            .map_err(failed)?;
        let known: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM cursors WHERE device=?1 AND agent=?2 AND path=?3)",
                params![device, agent.as_str(), path],
                |r| r.get(0),
            )
            .map_err(failed)?;
        if !known {
            let count: usize = tx
                .query_row(
                    "SELECT count(*) FROM cursors WHERE device=?1 AND agent=?2",
                    params![device, agent.as_str()],
                    |r| r.get(0),
                )
                .map_err(failed)?;
            if count >= hide_session::usage::CANDIDATE_LIMIT {
                return Err("usage_candidate_capacity");
            }
        }
        tx.execute(
            "INSERT OR IGNORE INTO backfills(device,agent) VALUES(?1,?2)",
            params![device, agent.as_str()],
        )
        .map_err(failed)?;
        let (completed, frozen_at): (bool, u64) = tx
            .query_row(
                "SELECT completed,frozen_at FROM backfills WHERE device=?1 AND agent=?2",
                params![device, agent.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(failed)?;
        let event_horizon = freeze_at(now, zone)?;
        let frozen_at = if completed {
            frozen_at.max(event_horizon)
        } else {
            frozen_at
        };
        tx.execute(
            "UPDATE backfills SET frozen_at=?3 WHERE device=?1 AND agent=?2",
            params![device, agent.as_str(), frozen_at],
        )
        .map_err(failed)?;
        let oldest = horizon(now, zone, DAILY_DAYS - 1)?;
        let mut outcome = Ingested::default();
        for event in &step.events {
            validate(event)?;
            if event.at_ms > now.saturating_add(DAY_MS) {
                outcome.invalid += 1;
                continue;
            }
            let key = key_bytes(&event.key)?;
            let previous = tx
                .query_row(STORED_CALL, params![node, agent.as_str(), key], |row| {
                    Ok((row.get::<_, String>(0)?, stored_call(row, 1)))
                })
                .optional()
                .map_err(failed)?;
            if let Some((day, original)) = previous {
                let original = original?;
                if same_accounting(&original, event) {
                    outcome.repeated += 1;
                    continue;
                }
                let counted = Counted {
                    device,
                    node,
                    agent: agent.as_str(),
                    day: &day,
                    call: &original,
                };
                if original.at_ms >= frozen_at && named::take_name(&tx, &counted, event)? {
                    outcome.updated += 1;
                    outcome.newest_ms = outcome.newest_ms.max(Some(original.at_ms));
                    continue;
                }
                let merged = if agent.repeats_calls() {
                    stream::merge(&tx, &counted, event, frozen_at)?
                } else {
                    None
                };
                match merged {
                    // The stored call keeps its own time.
                    Some(stream::Merged::Rewrote) => {
                        outcome.updated += 1;
                        outcome.newest_ms = outcome.newest_ms.max(Some(original.at_ms));
                    }
                    // A later view holding no new maximum changes nothing.
                    Some(stream::Merged::Same) => outcome.repeated += 1,
                    None => outcome.changed += 1,
                }
                continue;
            }
            let day = local_day(event.at_ms, zone)?;
            if day < oldest || event.at_ms < frozen_at {
                outcome.expired += 1;
                continue;
            }
            if calls >= EVENT_LIMIT {
                outcome.limited += 1;
                continue;
            }
            if !add_to_day(&tx, device, agent.as_str(), &day, event)? {
                outcome.limited += 1;
                continue;
            }
            insert_call(&tx, node, agent.as_str(), &day, event)?;
            calls += 1;
            outcome.added += 1;
            outcome.newest_ms = outcome.newest_ms.max(Some(event.at_ms));
        }
        tx.execute(
            "UPDATE devices SET calls=?2 WHERE device=?1",
            params![device, calls],
        )
        .map_err(failed)?;
        if outcome.limited > 0 {
            tx.execute(
                "UPDATE backfills SET limited=1 WHERE device=?1 AND agent=?2",
                params![device, agent.as_str()],
            )
            .map_err(failed)?;
        }
        tx.execute("INSERT INTO cursors VALUES(?1,?2,?3,?4,?5) ON CONFLICT(device,agent,path) DO UPDATE SET stamp=excluded.stamp,checkpoint=excluded.checkpoint",
            params![device,agent.as_str(),path,stamp,checkpoint]).map_err(failed)?;
        tx.commit().map_err(failed)?;
        Ok(outcome)
    }

    pub fn daily(&self) -> Result<Vec<Daily>, &'static str> {
        self.budget();
        let mut query = self
            .connection
            .prepare(
                "SELECT device,agent,day,model,totals FROM daily ORDER BY day,agent,model LIMIT ?1",
            )
            .map_err(failed)?;
        let mut rows = query.query([DAILY_LIMIT + 1]).map_err(failed)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(failed)? {
            let agent: String = row.get(1).map_err(failed)?;
            // An agent this build does not count, one a newer Hide does,
            // left days it does not show; they go with their days.
            if !super::query::counted_agent(&agent) {
                continue;
            }
            let text: String = row.get(4).map_err(failed)?;
            out.push(Daily {
                device: row.get(0).map_err(failed)?,
                agent,
                day: row.get(2).map_err(failed)?,
                model: row.get(3).map_err(failed)?,
                totals: decode(&text)?,
            });
            if out.len() > DAILY_LIMIT {
                return Err("usage_daily_capacity");
            }
        }
        Ok(out)
    }

    /// Runs `sql` on the ledger, for a test that breaks or mends a table.
    #[cfg(test)]
    pub(crate) fn execute_for_test(&self, sql: &str) {
        self.connection.execute_batch(sql).unwrap();
    }

    /// Hands `each` the own node's calls made at `since_ms` or later in
    /// `RECENT_CALLS` order, with their agent and assigned day, for the
    /// projects' costs (PRD lane-two-columns B31), and says whether more than
    /// `limit` were there. Each call is decoded, handed on and dropped, so nothing here
    /// grows with the calls read. It reads the 45-day `calls` table by
    /// `calls_node_at`, with a longer budget than a step's because it
    /// decodes every call, `each` included; the caller keeps the days it
    /// wants.
    pub fn recent_calls(
        &self,
        device: &str,
        since_ms: u64,
        limit: usize,
        mut each: impl FnMut(&str, &str, Event) -> Result<(), &'static str>,
    ) -> Result<bool, &'static str> {
        self.budget_of(Duration::from_secs(2));
        let mut query = self.connection.prepare(RECENT_CALLS).map_err(failed)?;
        let since = i64::try_from(since_ms).map_err(|_| "usage_timestamp_invalid")?;
        let mut rows = query
            .query(params![device, since, limit + 1])
            .map_err(failed)?;
        let mut read = 0;
        while let Some(row) = rows.next().map_err(failed)? {
            if read == limit {
                return Ok(true);
            }
            let text = |index| {
                row.get_ref(index)
                    .map_err(failed)?
                    .as_str()
                    .map_err(|_| "usage_store_decode")
            };
            each(text(0)?, text(1)?, stored_call(row, 2)?)?;
            read += 1;
        }
        Ok(false)
    }

    /// Completion is durable even when no events were found. Once completed,
    /// an old day is immutable even if every source checkpoint is lost.
    pub fn complete_backfill(
        &mut self,
        device: &str,
        agent: Agent,
        now: u64,
        zone: &jiff::tz::TimeZone,
    ) -> Result<(), &'static str> {
        valid_name(device, 128)?;
        self.budget();
        self.connection.execute("INSERT INTO backfills(device,agent,completed,frozen_at) VALUES(?1,?2,1,?3) ON CONFLICT(device,agent) DO UPDATE SET completed=1,frozen_at=max(frozen_at,excluded.frozen_at)", params![device,agent.as_str(),freeze_at(now,zone)?]).map_err(failed)?;
        self.prune(now, zone).map(|_| ())
    }

    pub fn backfill_complete(&self, device: &str, agent: Agent) -> Result<bool, &'static str> {
        self.budget();
        self.connection
            .query_row(
                "SELECT completed FROM backfills WHERE device=?1 AND agent=?2",
                params![device, agent.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map(|v| v.unwrap_or(false))
            .map_err(failed)
    }

    /// Expire whole days so a midnight boundary never loses only some of a
    /// day's dedup keys. First-backfill keys stay until completion.
    pub fn prune(&mut self, now: u64, zone: &jiff::tz::TimeZone) -> Result<bool, &'static str> {
        let oldest = horizon(now, zone, DAILY_DAYS - 1)?;
        let frozen = freeze_at(now, zone)?;
        self.budget();
        let tx = self.connection.transaction().map_err(failed)?;
        tx.execute(
            "UPDATE backfills SET frozen_at=max(frozen_at,?1) WHERE completed=1",
            [&frozen],
        )
        .map_err(failed)?;
        // A maintenance turn deletes at most 512 calls, 512 places and 512
        // rollups. Adjust the retained counter from those exact rows, never
        // COUNT an entire million-call node on each wake. A completed
        // backfill's `frozen_at` is at least `frozen` now, so its calls before
        // `frozen` are the expired ones.
        let nodes: Vec<(i64, String)> = {
            let mut query = tx
                .prepare("SELECT id,device FROM nodes ORDER BY id")
                .map_err(failed)?;
            query
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(failed)?
                .collect::<Result<_, _>>()
                .map_err(failed)?
        };
        let (mut expired, mut places) = (0, 0);
        for (node, device) in &nodes {
            if expired == 512 || places == 512 {
                break;
            }
            let keys: Vec<(String, Vec<u8>)> = {
                let mut query = tx
                    .prepare(
                        "SELECT agent,key FROM calls WHERE node=?1 AND at<?2 AND agent IN \
                         (SELECT agent FROM backfills WHERE device=?3 AND completed=1) LIMIT ?4",
                    )
                    .map_err(failed)?;
                query
                    .query_map(params![node, frozen, device, 512 - expired], |r| {
                        Ok((r.get(0)?, r.get(1)?))
                    })
                    .map_err(failed)?
                    .collect::<Result<_, _>>()
                    .map_err(failed)?
            };
            for (agent, key) in &keys {
                tx.execute(
                    "DELETE FROM calls WHERE node=?1 AND agent=?2 AND key=?3",
                    params![node, agent, key],
                )
                .map_err(failed)?;
            }
            tx.execute(
                "UPDATE devices SET calls=calls-?2 WHERE device=?1",
                params![device, keys.len()],
            )
            .map_err(failed)?;
            expired += keys.len();
            // A place whose newest call expired has no call left once its
            // agent's expired calls are all gone.
            places += tx
                .execute(
                    "DELETE FROM places WHERE id IN(SELECT p.id FROM places p WHERE p.node=?1 \
                     AND p.last_at<?2 AND p.agent IN(SELECT agent FROM backfills \
                     WHERE device=?3 AND completed=1) AND NOT EXISTS(SELECT 1 FROM calls c \
                     WHERE c.node=?1 AND c.agent=p.agent AND c.at<?2) LIMIT ?4)",
                    params![node, frozen, device, 512 - places],
                )
                .map_err(failed)?;
        }
        let days = tx
            .execute(
                "DELETE FROM daily WHERE rowid IN(SELECT rowid FROM daily WHERE day<?1 LIMIT 512)",
                [&oldest],
            )
            .map_err(failed)?;
        let ai_days = tx
            .execute(
                "DELETE FROM ai_daily WHERE rowid IN(SELECT rowid FROM ai_daily WHERE day<?1 LIMIT 512)",
                [&oldest],
            )
            .map_err(failed)?;
        let peer_ai_days = tx
            .execute(
                "DELETE FROM peer_ai_daily WHERE rowid IN(SELECT rowid FROM peer_ai_daily WHERE day<?1 LIMIT 512)",
                [&oldest],
            )
            .map_err(failed)?;
        // A call lost to the row cap on a day that is now gone no longer
        // makes the remaining days look incomplete.
        tx.execute(
            "UPDATE ai_state SET limited_day=NULL WHERE limited_day<?1",
            [&oldest],
        )
        .map_err(failed)?;
        tx.commit().map_err(failed)?;
        Ok(expired == 512 || places == 512 || days == 512 || ai_days == 512 || peer_ai_days == 512)
    }
}

impl Store {
    /// Whether a version 3 store's calls still wait in `events` to be moved
    /// ([`Self::convert`]). Until they are,
    /// nothing else reads or writes calls: a call still in `events` would
    /// not be found as already counted.
    pub fn converting(&self) -> Result<bool, &'static str> {
        self.budget();
        self.connection
            .query_row("SELECT EXISTS(SELECT 1 FROM events)", [], |r| r.get(0))
            .map_err(failed)
    }

    /// Moves the next version 3 calls into `calls`, at most
    /// [`CONVERT_BATCH`], in one transaction; answers how many it moved.
    /// `events` stays, empty, for an older build to open. A step that fails
    /// or is ended changes nothing, so the next one, in this process or
    /// after a restart, takes the same calls again.
    pub fn convert(&mut self) -> Result<usize, &'static str> {
        self.budget_of(CONVERT_BUDGET);
        let moved = self.convert_batch(false);
        self.budget();
        moved
    }

    /// One conversion step; `start` also makes the calls tables
    /// ([`START_CONVERSION`]), from the pages the step's deleted calls free.
    fn convert_batch(&mut self, start: bool) -> Result<usize, &'static str> {
        let tx = self.connection.transaction().map_err(failed)?;
        type Old = (i64, String, String, String, String, String);
        let rows: Vec<Old> = {
            let mut query = tx
                .prepare(
                    "SELECT rowid,device,agent,key,day,event FROM events ORDER BY rowid LIMIT ?1",
                )
                .map_err(failed)?;
            query
                .query_map([CONVERT_BATCH], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                })
                .map_err(failed)?
                .collect::<Result<_, _>>()
                .map_err(failed)?
        };
        // Freed first, so the batch's new rows reuse the pages its old rows
        // leave in a store at its page limit.
        if let Some((last, ..)) = rows.last() {
            tx.execute("DELETE FROM events WHERE rowid<=?1", [last])
                .map_err(failed)?;
        }
        if start {
            tx.execute_batch(&format!("{CALLS_SCHEMA}{START_CONVERSION}"))
                .map_err(failed)?;
        }
        let mut nodes = HashMap::new();
        for (_, device, agent, key, day, event) in &rows {
            let node = match nodes.get(device) {
                Some(node) => *node,
                None => {
                    let node: i64 = tx
                        .query_row("SELECT id FROM nodes WHERE device=?1", [device], |r| {
                            r.get(0)
                        })
                        .optional()
                        .map_err(failed)?
                        .ok_or("usage_store_inconsistent")?;
                    nodes.insert(device.clone(), node);
                    node
                }
            };
            let mut event: Event = decode(event)?;
            // The key column was the call's identity; the copy inside the
            // event is the one that goes.
            event.key = key.clone();
            validate(&event)?;
            insert_call(&tx, node, agent, day, &event)?;
        }
        tx.commit().map_err(failed)?;
        Ok(rows.len())
    }

    /// Whether more than half the file is free pages, as a conversion or a
    /// long quiet spell of pruning leaves it: SQLite reuses free pages but
    /// never gives them back on its own.
    pub fn compaction_due(&self) -> Result<bool, &'static str> {
        self.budget();
        let pages: u64 = self
            .connection
            .pragma_query_value(None, "page_count", |r| r.get(0))
            .map_err(failed)?;
        let free: u64 = self
            .connection
            .pragma_query_value(None, "freelist_count", |r| r.get(0))
            .map_err(failed)?;
        Ok(free * 2 > pages)
    }

    /// Rewrites the file without its free pages and empties the write-ahead
    /// log, so the disk holds what the store keeps. One `VACUUM`: ended or
    /// failed, the store stays as it was.
    pub fn compact(&mut self) -> Result<(), &'static str> {
        self.budget_of(COMPACT_BUDGET);
        let compacted = self
            .connection
            .execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(failed);
        self.budget();
        compacted
    }
}

/// A stored call and the day it was counted on.
struct Counted<'a> {
    device: &'a str,
    node: i64,
    agent: &'a str,
    day: &'a str,
    call: &'a Event,
}

/// The totals of one agent's one model on one day.
fn day_totals(
    tx: &rusqlite::Transaction<'_>,
    device: &str,
    agent: &str,
    day: &str,
    model: &str,
) -> Result<Option<Totals>, &'static str> {
    let totals: Option<String> = tx
        .query_row(
            "SELECT totals FROM daily WHERE device=?1 AND agent=?2 AND day=?3 AND model=?4",
            params![device, agent, day, model],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?;
    totals.map(|totals| decode(&totals)).transpose()
}

fn write_day_totals(
    tx: &rusqlite::Transaction<'_>,
    device: &str,
    agent: &str,
    day: &str,
    model: &str,
    totals: &Totals,
) -> Result<(), &'static str> {
    tx.execute(
        "INSERT INTO daily VALUES(?1,?2,?3,?4,?5) \
         ON CONFLICT(device,agent,day,model) DO UPDATE SET totals=excluded.totals",
        params![device, agent, day, model, encode(totals)?],
    )
    .map_err(failed)?;
    Ok(())
}

/// Counts `event` on `day` under its model; `false`, with nothing written,
/// when that takes a row the table has no room for.
fn add_to_day(
    tx: &rusqlite::Transaction<'_>,
    device: &str,
    agent: &str,
    day: &str,
    event: &Event,
) -> Result<bool, &'static str> {
    let totals = day_totals(tx, device, agent, day, &event.model)?;
    if totals.is_none() {
        let count: usize = tx
            .query_row("SELECT count(*) FROM daily", [], |r| r.get(0))
            .map_err(failed)?;
        if count >= DAILY_LIMIT {
            return Ok(false);
        }
    }
    let mut totals = totals.unwrap_or_default();
    totals.add(event)?;
    write_day_totals(tx, device, agent, day, &event.model, &totals)?;
    Ok(true)
}

/// A call's key as the 32 bytes its 64 hex digits spell (`validate`
/// checked them).
fn key_bytes(key: &str) -> Result<Vec<u8>, &'static str> {
    (0..key.len())
        .step_by(2)
        .map(|at| {
            key.get(at..at + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .ok_or("usage_key_invalid")
        })
        .collect()
}

/// Stores `event` as one call of `node`'s `agent` counted on `day`, and its
/// place, which keeps the newest call's time.
fn insert_call(
    tx: &rusqlite::Transaction<'_>,
    node: i64,
    agent: &str,
    day: &str,
    event: &Event,
) -> Result<(), &'static str> {
    let place: i64 = tx
        .query_row(
            "INSERT INTO places(node,agent,session,cwd,last_at) VALUES(?1,?2,?3,?4,?5) \
             ON CONFLICT(node,agent,session,cwd) DO UPDATE SET last_at=max(last_at,excluded.last_at) \
             RETURNING id",
            params![
                node,
                agent,
                event.session,
                event.cwd.as_deref().unwrap_or(""),
                event.at_ms
            ],
            |r| r.get(0),
        )
        .map_err(failed)?;
    let tokens = &event.tokens;
    tx.execute(
        "INSERT INTO calls VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
        params![
            node,
            agent,
            key_bytes(&event.key)?,
            event.at_ms,
            day,
            event.model,
            place,
            event.provider,
            tokens.input,
            tokens.output,
            tokens.cache_read,
            tokens.cache_write,
            tokens.cache_write_1h,
            tokens.reasoning,
            event.recorded_cost_micro_usd,
            event.incomplete,
        ],
    )
    .map_err(failed)?;
    Ok(())
}

/// The call whose columns start at `from` in `row`, in `STORED_CALL`'s
/// order: key, time, model, tokens, cost, incomplete, provider, session,
/// folder.
fn stored_call(row: &Row<'_>, from: usize) -> Result<Event, &'static str> {
    let at = |index: usize| from + index;
    let key: Vec<u8> = row.get(at(0)).map_err(failed)?;
    if key.len() != 32 {
        return Err("usage_store_decode");
    }
    let cwd: String = row.get(at(13)).map_err(failed)?;
    Ok(Event {
        key: key.iter().map(|byte| format!("{byte:02x}")).collect(),
        at_ms: row.get(at(1)).map_err(failed)?,
        model: row.get(at(2)).map_err(failed)?,
        tokens: Tokens {
            input: row.get(at(3)).map_err(failed)?,
            output: row.get(at(4)).map_err(failed)?,
            cache_read: row.get(at(5)).map_err(failed)?,
            cache_write: row.get(at(6)).map_err(failed)?,
            cache_write_1h: row.get(at(7)).map_err(failed)?,
            reasoning: row.get(at(8)).map_err(failed)?,
        },
        recorded_cost_micro_usd: row.get(at(9)).map_err(failed)?,
        incomplete: row.get(at(10)).map_err(failed)?,
        provider: row.get(at(11)).map_err(failed)?,
        session: row.get(at(12)).map_err(failed)?,
        cwd: (!cwd.is_empty()).then_some(cwd),
    })
}

/// Whether `next` bills what the stored call billed. A fork may change the
/// containing session or cwd; neither changes the billed call. A completed
/// call's accounting stays pinned while its call exists; the frozen-day
/// boundary protects it after expiry.
fn same_accounting(stored: &Event, next: &Event) -> bool {
    stored.at_ms == next.at_ms
        && stored.model == next.model
        && stored.tokens == next.tokens
        && stored.recorded_cost_micro_usd == next.recorded_cost_micro_usd
        && stored.provider == next.provider
        && stored.incomplete == next.incomplete
}

fn freeze_at(now: u64, zone: &jiff::tz::TimeZone) -> Result<u64, &'static str> {
    let day: jiff::civil::Date = horizon(now, zone, EVENT_DAYS as i64)?
        .parse()
        .map_err(|_| "usage_timestamp_invalid")?;
    let at = day
        .at(0, 0, 0, 0)
        .to_zoned(zone.clone())
        .map_err(|_| "usage_timestamp_invalid")?
        .timestamp()
        .as_millisecond();
    u64::try_from(at).map_err(|_| "usage_timestamp_invalid")
}

fn horizon(now: u64, zone: &jiff::tz::TimeZone, days: i64) -> Result<String, &'static str> {
    let today: jiff::civil::Date = local_day(now, zone)?
        .parse()
        .map_err(|_| "usage_timestamp_invalid")?;
    today
        .checked_sub(jiff::Span::new().days(days))
        .map(|d| d.to_string())
        .map_err(|_| "usage_timestamp_invalid")
}

pub(super) fn valid_name(text: &str, limit: usize) -> Result<(), &'static str> {
    if text.is_empty() || text.len() > limit || text.chars().any(char::is_control) {
        Err("usage_field_invalid")
    } else {
        Ok(())
    }
}

fn validate(event: &Event) -> Result<(), &'static str> {
    if event.key.len() != 64 || !event.key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("usage_key_invalid");
    }
    valid_name(&event.session, 128)?;
    valid_name(&event.model, 128)?;
    if let Some(cwd) = &event.cwd {
        valid_name(cwd, 4096)?;
    }
    if let Some(provider) = &event.provider {
        valid_name(provider, 128)?;
    }
    if event.tokens.cache_write_1h > event.tokens.cache_write
        || event
            .tokens
            .reasoning
            .is_some_and(|n| n > event.tokens.output)
    {
        return Err("usage_tokens_invalid");
    }
    Ok(())
}

fn encode<T: Serialize>(value: &T) -> Result<String, &'static str> {
    serde_json::to_string(value).map_err(|_| "usage_store_encode")
}

fn decode<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, &'static str> {
    serde_json::from_str(text).map_err(|_| "usage_store_decode")
}

#[cfg(test)]
mod tests;

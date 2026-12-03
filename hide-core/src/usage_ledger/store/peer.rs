//! Usage days another machine's Hide counted and handed to this one
//! (`hide_peer_protocol::core::Ask::Usage`). Its session days go into
//! `daily` under its device, its Hide AI days into `peer_ai_daily`, and
//! `peer_days` keeps when each other machine's days were last brought up to
//! date, answered or read here, so a machine that is away is shown as of then. Every answer replaces the days it
//! covers whole, so asking again converges and never adds twice. The tables
//! are made `IF NOT EXISTS` beside the others, so an older build opens the
//! store and ignores them.
use super::ai::AiTotals;
use super::*;

pub(super) const PEER_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS peer_ai_daily(device TEXT NOT NULL, day TEXT NOT NULL,
    provider TEXT NOT NULL, model TEXT NOT NULL, feature TEXT NOT NULL, totals TEXT NOT NULL,
    unknown INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(device,day,provider,model,feature));
CREATE INDEX IF NOT EXISTS peer_ai_daily_day ON peer_ai_daily(day);
CREATE TABLE IF NOT EXISTS peer_days(device TEXT PRIMARY KEY, way TEXT NOT NULL,
    at INTEGER NOT NULL);
";

/// One machine's answer, as the store keeps it: every kept day of `device`
/// from `since` up to `until` (exclusive; open when absent) is replaced by
/// `days` and `ai`. The device is the one this machine knows for the
/// connection that answered, never one the answer names.
/// When another machine's days were last brought up to date, and whether
/// they were read here (`read`) or handed over by its own Hide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Updated {
    pub device: String,
    pub read: bool,
    pub at: u64,
}

pub struct Received<'a> {
    pub device: &'a str,
    pub since: Option<&'a str>,
    pub until: Option<&'a str>,
    pub days: &'a [Daily],
    pub ai: &'a [AiRow],
    pub at: u64,
}

impl Store {
    pub fn receive(&mut self, received: &Received<'_>) -> Result<(), &'static str> {
        self.budget();
        let device = received.device;
        let since = received.since.unwrap_or("");
        // A day is `YYYY-MM-DD`, which sorts before `~`.
        let until = received.until.unwrap_or("~");
        let tx = self.connection.transaction().map_err(failed)?;
        tx.execute(
            "DELETE FROM daily WHERE device=?1 AND day>=?2 AND day<?3",
            params![device, since, until],
        )
        .map_err(failed)?;
        tx.execute(
            "DELETE FROM peer_ai_daily WHERE device=?1 AND day>=?2 AND day<?3",
            params![device, since, until],
        )
        .map_err(failed)?;
        for row in received.days {
            tx.execute(
                "INSERT INTO daily VALUES(?1,?2,?3,?4,?5) ON CONFLICT(device,agent,day,model) \
                 DO UPDATE SET totals=excluded.totals",
                params![device, row.agent, row.day, row.model, encode(&row.totals)?],
            )
            .map_err(failed)?;
        }
        for row in received.ai {
            let totals = AiTotals {
                totals: row.totals.clone(),
                attempts: Some(row.attempts),
            };
            tx.execute(
                "INSERT INTO peer_ai_daily VALUES(?1,?2,?3,?4,?5,?6,?7) \
                 ON CONFLICT(device,day,provider,model,feature) \
                 DO UPDATE SET totals=excluded.totals,unknown=excluded.unknown",
                params![
                    device,
                    row.day,
                    row.provider,
                    row.model,
                    row.feature,
                    encode(&totals)?,
                    row.unknown
                ],
            )
            .map_err(failed)?;
        }
        // The caps hold for every machine's rows together; an answer past
        // them is refused whole and its days stay as they were.
        let days: usize = tx
            .query_row("SELECT count(*) FROM daily", [], |r| r.get(0))
            .map_err(failed)?;
        if days > DAILY_LIMIT {
            return Err("usage_daily_capacity");
        }
        let ai: usize = tx
            .query_row("SELECT count(*) FROM peer_ai_daily", [], |r| r.get(0))
            .map_err(failed)?;
        if ai > AI_ROW_LIMIT {
            return Err("usage_ai_capacity");
        }
        updated(&tx, device, "asked", received.at)?;
        tx.commit().map_err(failed)
    }

    /// A device read here was brought up to date at `at`.
    pub fn read_through(&mut self, device: &str, at: u64) -> Result<(), &'static str> {
        self.budget();
        updated(&self.connection, device, "read", at)
    }

    /// The Hide AI days other machines handed this one, with their device.
    pub fn peer_ai_rows(&self) -> Result<Vec<(String, AiRow)>, &'static str> {
        self.budget();
        let mut query = self
            .connection
            .prepare(
                "SELECT device,day,provider,model,feature,totals,unknown FROM peer_ai_daily \
                 ORDER BY device,day,provider,model,feature LIMIT ?1",
            )
            .map_err(failed)?;
        let mut rows = query.query([AI_ROW_LIMIT + 1]).map_err(failed)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(failed)? {
            if out.len() % 1024 == 0 {
                self.budget();
            }
            let totals: AiTotals = decode(&row.get::<_, String>(5).map_err(failed)?)?;
            let attempts = totals.attempts();
            out.push((
                row.get(0).map_err(failed)?,
                AiRow {
                    day: row.get(1).map_err(failed)?,
                    provider: row.get(2).map_err(failed)?,
                    model: row.get(3).map_err(failed)?,
                    feature: row.get(4).map_err(failed)?,
                    totals: totals.totals,
                    attempts,
                    unknown: row.get(6).map_err(failed)?,
                },
            ));
            if out.len() > AI_ROW_LIMIT {
                return Err("usage_ai_capacity");
            }
        }
        Ok(out)
    }

    /// When each other machine's days were last brought up to date.
    pub fn updated(&self) -> Result<Vec<Updated>, &'static str> {
        self.budget();
        let mut query = self
            .connection
            .prepare("SELECT device,way,at FROM peer_days ORDER BY device LIMIT ?1")
            .map_err(failed)?;
        query
            .query_map([DEVICE_LIMIT + 1], |r| {
                Ok(Updated {
                    device: r.get(0)?,
                    read: r.get::<_, String>(1)? == "read",
                    at: r.get(2)?,
                })
            })
            .map_err(failed)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(failed)
    }
}

fn updated(
    connection: &rusqlite::Connection,
    device: &str,
    way: &str,
    at: u64,
) -> Result<(), &'static str> {
    connection
        .execute(
            "INSERT INTO peer_days VALUES(?1,?2,?3) \
             ON CONFLICT(device) DO UPDATE SET way=excluded.way,at=excluded.at",
            params![device, way, at],
        )
        .map(|_| ())
        .map_err(failed)
}

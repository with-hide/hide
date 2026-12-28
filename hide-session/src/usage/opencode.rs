//! What each step of an OpenCode session spent, from the session's own
//! messages: an assistant's message is one model call, and a compaction's one
//! more, each with its tokens once it ended. The request that names a session
//! stands in no message, only in the session's running total, and is not
//! counted.
//!
//! A fork copies every message before it into the new conversation, times and
//! tokens as they were, and a call counts in the conversation it was made in.
//! OpenCode 2 marks its forks and OpenCode 1 did not, so a copy is told by what
//! it is in both: the same message, written at the same time, stands under an
//! older id in another conversation. Two things are left out of that: when it
//! was completed, which the move from OpenCode 1 wrote anew, and a compaction's
//! `metadata`, which names messages by the ids of its own conversation.

use std::collections::BTreeMap;
use std::path::Path;

use rusqlite::params;
use serde::Deserialize;

use super::records::{bounded, required};
use super::{Candidate, Checkpoint, Event, PARSER_VERSION, Step, Tokens, key};
use crate::ReadRefusal;
use crate::opencode::{SCAN_LIMIT_BYTES, newest, open_at, stands, with_read};
use crate::rows::split;

/// The messages one step reads.
const STEP_ROWS: usize = 1024;

/// The sessions of `database` written since `since_ms`, a subagent's among
/// them: a model call of a subagent is spent as any other.
pub(crate) fn list(
    database: &Path,
    since_ms: u64,
    limit: usize,
) -> Result<Vec<Candidate>, ReadRefusal> {
    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    let found = newest(database, true, (since_ms, u64::MAX), limit, limit)?;
    Ok(found
        .into_iter()
        .filter(|session| session.reach > 0)
        .filter_map(|session| {
            Some(Candidate {
                path: hide_platform::path::to_wire(&database.join(session.id)).ok()?,
                size: session.reach,
                modified_ms: session.written_ms,
            })
        })
        .collect())
}

#[derive(Deserialize)]
struct Spent {
    input: u64,
    output: u64,
    #[serde(default)]
    reasoning: u64,
    cache: Cache,
}

#[derive(Deserialize)]
struct Cache {
    read: u64,
    write: u64,
}

/// One message as its row's fields.
struct Message {
    seq: u64,
    id: String,
    at_ms: u64,
    /// `None` for a message too long to look into or that is not JSON.
    spent: Option<Fields>,
}

struct Fields {
    tokens: Option<String>,
    cost: Option<f64>,
    model: Option<String>,
    provider: Option<String>,
    /// A step that ended with no error, which says what it spent.
    finished: bool,
    copied: bool,
}

/// One step's read of the session `path` names, on from `saved`.
pub(crate) fn read(path: &Path, saved: Checkpoint) -> Result<Step, ReadRefusal> {
    let (database, id) = split(path).ok_or("label_session_id_invalid")?;
    let (found, step) = with_read(database, |connection, _| {
        let (created, cwd): (u64, Option<String>) = connection.query_row(
            "SELECT time_created, directory FROM session_v2 WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let identity = created.to_string();
        let rescanned = match saved.identity.as_deref() {
            None => false,
            Some(taken) => {
                taken != identity
                    || saved.parser_version != PARSER_VERSION
                    || !stands(connection, id, saved.offset)?
            }
        };
        let mut checkpoint = if rescanned {
            Checkpoint::default()
        } else {
            saved
        };
        checkpoint.identity = Some(identity);
        checkpoint.parser_version = PARSER_VERSION;
        let open = open_at(connection, id)?.unwrap_or(u64::MAX);
        let same = |row: &str| format!("json_remove({row}.data, '$.time.completed', '$.metadata')");
        let found = connection
            .prepare(&format!(
                "SELECT m.seq, m.id, m.time_created, m.looked, \
                 CASE WHEN m.looked THEN json_extract(m.data, '$.tokens') END, \
                 CASE WHEN m.looked THEN json_extract(m.data, '$.cost') END, \
                 CASE WHEN m.looked THEN json_extract(m.data, '$.model.id') END, \
                 CASE WHEN m.looked THEN json_extract(m.data, '$.model.providerID') END, \
                 CASE WHEN m.looked THEN m.type = 'assistant' \
                  AND json_extract(m.data, '$.time.completed') IS NOT NULL \
                  AND json_extract(m.data, '$.error') IS NULL END, \
                 CASE WHEN m.looked THEN EXISTS (SELECT 1 FROM session_message o \
                  WHERE o.time_created = m.time_created AND o.id < m.id AND o.type = m.type \
                  AND o.session_id <> m.session_id \
                  AND CASE WHEN json_valid(o.data) THEN {} = {} END) END \
                 FROM (SELECT *, octet_length(data) <= {SCAN_LIMIT_BYTES} AND json_valid(data) \
                  AS looked FROM session_message) m \
                 WHERE m.session_id = ?1 AND m.seq >= ?2 AND m.seq < ?3 \
                 AND m.type IN ('assistant', 'compaction') ORDER BY m.seq LIMIT ?4",
                same("o"),
                same("m"),
            ))?
            .query_map(
                params![
                    id,
                    i64::try_from(checkpoint.offset).unwrap_or(i64::MAX),
                    i64::try_from(open).unwrap_or(i64::MAX),
                    STEP_ROWS as i64
                ],
                |row| {
                    Ok(Message {
                        seq: row.get(0)?,
                        id: row.get(1)?,
                        at_ms: row.get(2)?,
                        spent: if row.get(3)? {
                            Some(Fields {
                                tokens: row.get(4)?,
                                cost: row.get(5)?,
                                model: row.get(6)?,
                                provider: row.get(7)?,
                                finished: row.get(8)?,
                                copied: row.get(9)?,
                            })
                        } else {
                            None
                        },
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((found, (checkpoint, rescanned, cwd)))
    })?;
    let (mut checkpoint, rescanned, cwd) = step;
    let has_more = found.len() == STEP_ROWS;
    if let Some(last) = found.last() {
        checkpoint.offset = last.seq + 1;
    }
    checkpoint.finished = !has_more;
    let mut step = Step {
        events: Vec::new(),
        checkpoint,
        read_bytes: 0,
        has_more,
        rescanned,
        skipped: BTreeMap::new(),
    };
    for message in found {
        // SQLite looked into the row; what left it is the call's few fields.
        step.read_bytes += message.spent.as_ref().map_or(0, |fields| {
            fields.tokens.as_ref().map_or(0, String::len) as u64
        });
        match event(message, id, cwd.clone()) {
            Ok(Some(event)) => step.events.push(event),
            Ok(None) => {}
            Err(reason) => *step.skipped.entry(reason.into()).or_default() += 1,
        }
    }
    Ok(step)
}

fn event(
    message: Message,
    session: &str,
    cwd: Option<String>,
) -> Result<Option<Event>, &'static str> {
    let spent = message.spent.ok_or("record_invalid")?;
    if spent.copied {
        return Ok(None);
    }
    let Some(tokens) = spent.tokens else {
        // A step that failed or was cut before the provider said what it
        // spent, or a compaction made with no call of its own.
        return if spent.finished {
            Err("usage_missing")
        } else {
            Ok(None)
        };
    };
    let tokens: Spent = serde_json::from_str(&tokens).map_err(|_| "tokens_missing")?;
    let output = tokens
        .output
        .checked_add(tokens.reasoning)
        .ok_or("tokens_inconsistent")?;
    let cost = match spent.cost {
        Some(cost) if !cost.is_finite() || cost < 0. || cost * 1e6 >= u64::MAX as f64 => {
            return Err("cost_invalid");
        }
        // OpenCode writes zero where it knows no price.
        Some(cost) if cost > 0. => Some((cost * 1e6).round() as u64),
        _ => None,
    };
    Ok(Some(Event {
        key: key(&[&required(Some(message.id), 128)?]),
        at_ms: message.at_ms,
        // A compaction that failed names no model.
        model: match spent.model {
            Some(model) => required(Some(model), 128)?,
            None => super::UNNAMED_MODEL.to_owned(),
        },
        tokens: Tokens {
            input: tokens.input,
            output,
            cache_read: tokens.cache.read,
            cache_write: tokens.cache.write,
            cache_write_1h: 0,
            reasoning: Some(tokens.reasoning).filter(|tokens| *tokens > 0),
        }
        .consistent()?,
        recorded_cost_micro_usd: cost,
        session: required(Some(session.to_owned()), 128)?,
        // A folder no project can be found by is no folder.
        cwd: bounded(cwd, 4096).unwrap_or(None),
        provider: bounded(spent.provider, 128)?,
        incomplete: false,
    }))
}

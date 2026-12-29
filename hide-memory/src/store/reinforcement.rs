//! How strongly the operator stands behind a card, for the order the hooks
//! give cards in: the session-start index and a prompt's matched bodies.
//!
//! A card the operator said in more separate sessions, and said more
//! recently, comes first; one said once long ago, or never said by the
//! operator at all, sinks. Saying it again in the same session counts once.
//! The weight only orders cards a hook would already give: it never lets a
//! card past the matcher's minimum score.

use super::*;
use std::collections::{BTreeMap, HashMap};

/// The operator's words behind each active card's current text, one row per
/// source: the card, the session, when it was said, the words' digest (a
/// source from before digests stands for itself) and when the session
/// started.
///
/// Only sources of a revision with the current text count: a correction that
/// replaced the text does not inherit the old text's sessions, and an Undo
/// that brings the old text back does not keep the replacement's. Revisions
/// with the same text (a lifecycle move copies it, an Undo returns to it) are
/// one text. Every join is a key lookup: the card's sources by the primary
/// key that starts with `item_id`, their revision by `(item_id,revision)`,
/// their session by `session_sources`' primary key.
const SAID: &str = "SELECT i.id,s.provider||':'||s.session_id,s.at_ms,COALESCE(s.words,s.provider||':'||s.session_id||':'||s.event_offset),ss.started_at_ms \
FROM memory_items i JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision \
JOIN memory_sources s ON s.item_id=i.id AND s.human=1 \
JOIN memory_revisions v ON v.item_id=s.item_id AND v.revision=s.revision AND v.body=r.body \
LEFT JOIN session_sources ss ON ss.project_id=i.project_id AND ss.provider=s.provider AND ss.id=s.session_id \
WHERE i.project_id=?1 AND i.lifecycle='active'";

/// One source of the operator's words behind a card's current text.
struct Said {
    session: String,
    at: Option<u64>,
    words: String,
    started: Option<u64>,
}

/// What the operator's words behind a card come to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Support {
    /// The sessions that first said one of them.
    pub sessions: u64,
    /// The last time one of those sessions said one of them.
    pub last_said_at_ms: Option<u64>,
}

/// Rows read, and cards tallied, between two looks at the caller's expiry.
const EXPIRY_STRIDE: usize = 256;

/// The support of every active card of `project_id`, or of `items` alone,
/// or `None` once `expired` says the caller's deadline passed. A card with
/// more of the operator's sources than [`crate::CARD_SOURCE_LIMIT`], which
/// no write leaves, fails the read rather than being counted in part.
pub(super) fn support(
    connection: &Connection,
    project_id: &str,
    items: Option<&[String]>,
    expired: &dyn Fn() -> bool,
) -> Result<Option<HashMap<String, Support>>, MemoryError> {
    let mut statement;
    let mut rows = match items {
        None => {
            statement = connection.prepare_cached(SAID)?;
            statement.query([project_id])?
        }
        Some(items) => {
            let ids = serde_json::to_string(items)
                .map_err(|error| MemoryError::InvalidState(error.to_string()))?;
            statement = connection.prepare_cached(&format!(
                "{SAID} AND i.id IN (SELECT value FROM json_each(?2))"
            ))?;
            statement.query(params![project_id, ids])?
        }
    };
    let mut said = HashMap::<String, Vec<Said>>::new();
    let mut read = 0;
    while let Some(row) = rows.next()? {
        read += 1;
        if read % EXPIRY_STRIDE == 0 && expired() {
            return Ok(None);
        }
        let item: String = row.get(0)?;
        let sources = said.entry(item).or_default();
        if sources.len() == crate::CARD_SOURCE_LIMIT {
            return Err(MemoryError::Integrity(format!(
                "memory_card_sources_over_limit:{}",
                row.get::<_, String>(0)?
            )));
        }
        sources.push(Said {
            session: row.get(1)?,
            at: row.get(2)?,
            words: row.get(3)?,
            started: row.get(4)?,
        });
    }
    let mut support = HashMap::with_capacity(said.len());
    for (tallied, (item, said)) in said.into_iter().enumerate() {
        if tallied % EXPIRY_STRIDE == 0 && expired() {
            return Ok(None);
        }
        support.insert(item, tally(&said));
    }
    Ok(Some(support))
}

/// The fewest sessions the operator asked for a thing in before a session
/// starts with it: what was said once or twice may have been about that task.
const ASKED_SESSIONS: u64 = 3;

/// What the operator keeps asking for, by the card that says the same.
pub(super) struct Asked {
    pub support: Support,
    /// The one line an agent would follow to spare the operator saying it
    /// again, as the analysis last wrote it.
    pub line: String,
}

impl MemoryStore {
    /// In how many sessions the operator asked for what a card says, by card
    /// number, of the cards every session starts with for it.
    pub fn asked_cards(&self, project_id: &str) -> Result<HashMap<u64, u64>, MemoryError> {
        let asked = asked(&self.connection, project_id, &|| false)?.unwrap_or_default();
        let mut number = self
            .connection
            .prepare("SELECT number FROM memory_items WHERE id=?1")?;
        asked
            .into_iter()
            .map(|(item_id, asked)| {
                let number = number.query_row([item_id], |row| row.get(0))?;
                Ok((number, asked.support.sessions))
            })
            .collect()
    }
}

/// The repeated requests ([`super::repeats`]) of a Project, oldest first. A
/// procedure, such as an automation's prompt that comes every morning, is a
/// skill's to hold and no way of working.
const ASKED: &str = "SELECT q.meaning,q.provider||':'||q.session_id,q.at_ms,COALESCE(q.words,q.provider||':'||q.session_id||':'||q.event_offset),ss.started_at_ms,q.line,q.item_id \
FROM repeat_requests q LEFT JOIN session_sources ss ON ss.project_id=q.project_id AND ss.provider=q.provider AND ss.id=q.session_id \
WHERE q.project_id=?1 AND q.procedure=0 ORDER BY q.at_ms,q.provider,q.session_id,q.event_offset";

/// When each corrected card's current text was first written, of the cards
/// that said something else before it. What was asked for before then was
/// asked of another text.
const CORRECTED: &str = "SELECT i.id,(SELECT MIN(v.created_at_ms) FROM memory_revisions v WHERE v.item_id=i.id AND v.body=r.body) \
FROM memory_items i JOIN memory_revisions r ON r.item_id=i.id AND r.revision=i.current_revision \
WHERE i.project_id=?1 AND EXISTS(SELECT 1 FROM memory_revisions p WHERE p.item_id=i.id AND p.revision<(SELECT MIN(v.revision) FROM memory_revisions v WHERE v.item_id=i.id AND v.body=r.body))";

/// The cards folded into another ([`super::merges`]), oldest merge first,
/// with the one that stands for each and when it began to.
const FOLDED: &str = "SELECT json_extract(a.value,'$.id'),c.item_id,c.at_ms FROM card_changes c,json_each(c.data,'$.absorbed') a \
WHERE c.project_id=?1 AND c.kind='merge' AND c.undone_at_ms IS NULL ORDER BY c.id";

/// What the operator asked for in [`ASKED_SESSIONS`] sessions or more, by the
/// card each request last named, or the card that one was folded into. The
/// analysis names whichever card says the same that day, so one request's
/// asks name several: each counts by the card it named itself, unless that
/// card's text was corrected since, as only the current text's sources count
/// for a card. An ask that named none goes by the newest one that did, so a
/// correction of that card ends it too. A request
/// no card says the same as is left out: only a card can be forgotten,
/// corrected or held. A card two requests name takes the one said in more
/// sessions. `None` once `expired`.
pub(super) fn asked(
    connection: &Connection,
    project_id: &str,
    expired: &dyn Fn() -> bool,
) -> Result<Option<HashMap<String, Asked>>, MemoryError> {
    struct Ask {
        said: Said,
        line: String,
        card: Option<String>,
    }
    let mut statement = connection.prepare_cached(ASKED)?;
    let mut rows = statement.query([project_id])?;
    let mut requests = BTreeMap::<String, Vec<Ask>>::new();
    let mut read = 0;
    while let Some(row) = rows.next()? {
        read += 1;
        if read % EXPIRY_STRIDE == 0 && expired() {
            return Ok(None);
        }
        requests.entry(row.get(0)?).or_default().push(Ask {
            said: Said {
                session: row.get(1)?,
                at: row.get(2)?,
                words: row.get(3)?,
                started: row.get(4)?,
            },
            line: row.get(5)?,
            card: row.get(6)?,
        });
    }
    let mut asked = HashMap::<String, Asked>::new();
    if requests.is_empty() {
        return Ok(Some(asked));
    }
    let corrected = connection
        .prepare_cached(CORRECTED)?
        .query_map([project_id], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<HashMap<String, u64>>>()?;
    let folded = connection
        .prepare_cached(FOLDED)?
        .query_map([project_id], |row| {
            Ok((row.get(0)?, (row.get(1)?, row.get(2)?)))
        })?
        .collect::<rusqlite::Result<HashMap<String, (String, u64)>>>()?;
    // The card that stands for `named` now, and since when what was asked of
    // `named` is asked of that card's text.
    let stands = |named: &str| -> (String, Option<u64>) {
        let mut card = named.to_owned();
        let mut since = corrected.get(&card).copied();
        // A card is folded once, so the steps end; the bound is for a store
        // that says otherwise.
        for _ in 0..folded.len() {
            let Some((kept, at)) = folded.get(&card) else {
                break;
            };
            card.clone_from(kept);
            // A correction from before the fold is what the folded card was
            // found to say too.
            let later = corrected.get(&card).copied().filter(|time| time >= at);
            since = since.max(later);
        }
        (card, since)
    };
    for asks in requests.into_values() {
        let named = asks
            .iter()
            .map(|ask| ask.card.as_deref().map(stands))
            .collect::<Vec<_>>();
        let Some((_, unnamed)) = named.iter().flatten().next_back().cloned() else {
            continue;
        };
        let mut stands_by = None;
        let mut line = String::new();
        let mut said = Vec::new();
        for (ask, card) in asks.into_iter().zip(named) {
            let since = card.as_ref().map_or(unnamed, |(_, since)| *since);
            if since.is_some() && ask.said.at < since {
                continue;
            }
            stands_by = card.map(|(card, _)| card).or(stands_by);
            line = ask.line;
            said.push(ask.said);
        }
        let Some(card) = stands_by else {
            continue;
        };
        let support = tally(&said);
        let more = asked
            .get(&card)
            .is_none_or(|held| held.support.sessions < support.sessions);
        if support.sessions >= ASKED_SESSIONS && more {
            asked.insert(card, Asked { support, line });
        }
    }
    Ok(Some(asked))
}

/// Counts each thing said once, for the session that said it first.
///
/// The same words in several sessions are one thing said: a forked session
/// copies its parent's words, under the fork's time (Codex) or the parent's
/// (Grok, Pi), and the copy is not the operator saying it again. The first
/// session is the one that started earliest, since a fork starts after the
/// session it copies; then the one that said it earliest; and when neither
/// tells them apart, the smaller session name, a choice with no meaning that
/// only keeps the answer the same on every read. A session with no known
/// start comes after every one with a start.
///
/// The last time is the newest of every source in a session that first said
/// its words, so the operator confirming a card again in the same session
/// makes it recent, and a copy never does.
fn tally(said: &[Said]) -> Support {
    fn order(source: &Said) -> (bool, Option<u64>, bool, Option<u64>, &str) {
        (
            source.started.is_none(),
            source.started,
            source.at.is_none(),
            source.at,
            &source.session,
        )
    }
    let mut first = HashMap::<&str, &Said>::new();
    for source in said {
        first
            .entry(&source.words)
            .and_modify(|held| {
                if order(source) < order(held) {
                    *held = source;
                }
            })
            .or_insert(source);
    }
    let sessions = first
        .values()
        .map(|source| source.session.as_str())
        .collect::<HashSet<_>>();
    let last_said_at_ms = said
        .iter()
        .filter(|source| first[source.words.as_str()].session == source.session)
        .filter_map(|source| source.at)
        .max();
    Support {
        sessions: sessions.len() as u64,
        last_said_at_ms,
    }
}

/// What a source keeps of the operator's words: a digest of the text with its
/// spacing settled, enough to tell the same words in another session apart
/// from new ones, never the words themselves.
pub fn words_digest(text: &str) -> String {
    let settled = text.split_whitespace().collect::<Vec<_>>().join(" ");
    hex_encode(&Sha256::digest(settled.as_bytes())[..16])
}

/// The age at which a card's weight is half what it was when the operator
/// last said it.
const HALF_WEIGHT_AGE_MS: u64 = 30 * DAY_MS;

/// The weight of `support` for a card whose current text was written at
/// `written_at_ms`, which stands for when it was last said when the operator
/// never said it: one plus the log of one plus the sessions, so the second
/// session counts more than the sixth and no count runs away, divided by one
/// plus the age in [`HALF_WEIGHT_AGE_MS`] units, so it halves at 30 days,
/// thirds at 60, and never reaches zero.
pub(super) fn weight(support: Support, written_at_ms: u64, now_ms: u64) -> f64 {
    let last = support.last_said_at_ms.unwrap_or(written_at_ms);
    let age = now_ms.saturating_sub(last) as f64 / HALF_WEIGHT_AGE_MS as f64;
    (1.0 + (support.sessions as f64).ln_1p()) / (1.0 + age)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 100 * DAY_MS;

    fn said(sessions: u64, at: u64) -> Support {
        Support {
            sessions,
            last_said_at_ms: Some(at),
        }
    }

    #[test]
    fn more_sessions_weigh_more_and_each_one_less_than_the_last() {
        let one = weight(said(1, NOW), 0, NOW);
        let two = weight(said(2, NOW), 0, NOW);
        let six = weight(said(6, NOW), 0, NOW);
        assert!(weight(said(0, NOW), 0, NOW) < one && one < two && two < six);
        assert!(two - one > weight(said(7, NOW), 0, NOW) - six);
    }

    #[test]
    fn the_weight_halves_after_thirty_days_and_never_reaches_zero() {
        let fresh = weight(said(1, NOW), 0, NOW);
        assert!((weight(said(1, NOW - 30 * DAY_MS), 0, NOW) - fresh / 2.0).abs() < 1e-9);
        assert!(weight(said(1, 0), 0, 10_000 * DAY_MS) > 0.0);
        // A time ahead of the clock counts as now.
        assert_eq!(weight(said(1, NOW + DAY_MS), 0, NOW), fresh);
        // Never said by the operator: as old as its text.
        assert_eq!(weight(Support::default(), NOW, NOW), 1.0);
    }

    #[test]
    fn the_same_words_with_other_spacing_have_one_digest() {
        assert_eq!(
            words_digest("Run tests\nwith  nextest "),
            words_digest("Run tests with nextest")
        );
        assert_ne!(
            words_digest("Run tests with nextest"),
            words_digest("Run tests with cargo")
        );
    }
}
